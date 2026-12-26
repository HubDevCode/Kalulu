//! Un collegamento con un altro dispositivo, dalla presentazione all'abbinamento.
//! Qui non c'è rete: entrano ed escono solo testi.

use kalulu_lang::tr;
use crate::crypto::{self, Claim, Key, Material, Pair, Role};
use crate::playback::SyncMessage;
use crate::wire::{
    self, Assembler, AuthResult, Bye, Commit, DeviceInfo, Envelope, Hello, Identity, MAX_FRAME,
    Ping, Proof, VERSION, kind,
};
use serde::Serialize;
use serde::de::DeserializeOwned;

const HANDSHAKE: i64 = 10_000;
const PAIRING: i64 = 5 * 60_000;
const ASSEMBLY: i64 = 10_000;
const SILENCE: i64 = 20_000;

/// L'account di YouTube, ridotto a quello che serve per sapere se è lo stesso.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Account {
    /// Senza accesso: ci si abbina con altri senza accesso.
    #[default]
    Anonymous,
    /// C'è un account ma non si sa ancora quale.
    Unresolved,
    /// Il codice dato da [`kalulu_youtube::YouTube::account_id`].
    Known(String),
}

impl Account {
    pub fn fingerprint(&self) -> String {
        match self {
            Self::Known(id) => crypto::fingerprint(id),
            _ => String::new(),
        }
    }
}

/// Perché un dispositivo ha rifiutato l'altro.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    OtherAccount,
    UnknownAccount,
    NotPaired,
    Rejected,
    Storage,
    Other,
}

impl Refusal {
    const NAMES: [(Self, &str); 5] = [
        (Self::OtherAccount, "account-mismatch"),
        (Self::UnknownAccount, "account-unresolved"),
        (Self::NotPaired, "not-paired"),
        (Self::Rejected, "pairing-rejected"),
        (Self::Storage, "pairing-storage-failed"),
    ];

    fn name(self) -> &'static str {
        let found = Self::NAMES.iter().find(|(r, _)| *r == self);
        found.map_or("", |(_, n)| n)
    }

    fn from_name(name: &str) -> Self {
        let found = Self::NAMES.iter().find(|(_, n)| *n == name);
        found.map_or(Self::Other, |(r, _)| *r)
    }
}

#[derive(Debug, PartialEq)]
pub enum Step {
    /// Si sa chi è: ora serve [`Link::identify`].
    Known,
    /// C'è da confrontare un codice. Con `ask` serve la conferma di chi è qui.
    Code {
        code: String,
        ask: bool,
    },
    /// Hanno confermato tutti e due: salvare e poi [`Link::saved`].
    Save(Key),
    Connected,
    Info(DeviceInfo),
    Playback(Box<SyncMessage>),
    /// Uno dei due ha detto di no: il collegamento va chiuso.
    Refused(Refusal),
    /// L'altro chiude di proposito.
    Bye,
}

/// Qualcosa non torna nel protocollo: il collegamento va chiuso.
#[derive(Debug, PartialEq)]
pub struct Violation(pub &'static str);

type Steps = Result<Vec<Step>, Violation>;

pub struct Link {
    pub incoming: bool,
    /// Chi ci si aspetta di trovare; `None` con un indirizzo scritto a mano.
    expected: Option<String>,
    /// Falso se ci si è collegati da soli: allora non si chiede un abbinamento nuovo.
    may_pair: bool,
    pub account: Account,
    material: Material,
    private: Option<Pair>,
    commit: Option<Commit>,
    pub peer: Option<String>,
    pub transcript: Option<Key>,
    keys: Option<(Key, Key)>,
    secret: Key,
    local: Identity,
    remote: Option<Identity>,
    saved: Option<Key>,
    proof_sent: bool,
    asked: bool,
    approved: bool,
    peer_approved: bool,
    committed: bool,
    peer_committed: bool,
    pub connected: bool,
    pub playback: bool,
    sent: i64,
    received: i64,
    last_heard: i64,
    deadline: i64,
    assembler: Assembler,
    assembly_deadline: i64,
    now: i64,
    /// Testi da spedire, nell'ordine.
    pub out: Vec<String>,
}

fn read<T: DeserializeOwned>(text: &str) -> Result<T, Violation> {
    serde_json::from_str(text).map_err(|_| Violation("messaggio illeggibile"))
}

fn check(good: bool, problem: &'static str) -> Result<(), Violation> {
    if good {
        Ok(())
    } else {
        Err(Violation(problem))
    }
}

impl Link {
    pub fn new(
        incoming: bool,
        device: &str,
        account: Account,
        expected: Option<String>,
        may_pair: bool,
        now: i64,
    ) -> Self {
        let private = Pair::new();
        let material = Material {
            role: if incoming {
                Role::Responder
            } else {
                Role::Initiator
            },
            device: device.into(),
            nonce: crypto::random::<{ crypto::NONCE }>().to_vec(),
            public: private.public.clone(),
        };
        let mut link = Self {
            incoming,
            expected,
            may_pair,
            account,
            private: Some(private),
            commit: None,
            peer: None,
            transcript: None,
            keys: None,
            secret: [0; 32],
            local: Identity::default(),
            remote: None,
            saved: None,
            proof_sent: false,
            asked: false,
            approved: false,
            peer_approved: false,
            committed: false,
            peer_committed: false,
            connected: false,
            playback: false,
            sent: 0,
            received: 0,
            last_heard: now,
            deadline: now + HANDSHAKE,
            assembler: Assembler::default(),
            assembly_deadline: i64::MAX,
            now,
            out: Vec::new(),
            material,
        };
        let commit = Commit {
            version: VERSION,
            role: link.role().name().into(),
            device_id: device.into(),
            commitment: crypto::encode(&link.material.commitment()),
        };
        link.send_plain(kind::COMMIT, &commit);
        link
    }

    /// Vero se cambiando account il collegamento resta buono.
    pub fn any_account(&self) -> bool {
        self.remote.as_ref().is_some_and(|r| r.any_account)
    }

    fn role(&self) -> Role {
        self.material.role
    }

    // ---- Spedire ----

    fn send_plain(&mut self, kind: &str, payload: &impl Serialize) {
        self.push(kind, json(payload), false, 0);
    }

    fn push(&mut self, kind: &str, payload: String, encrypted: bool, seq: i64) {
        self.out.push(json(&Envelope {
            kind: kind.into(),
            payload,
            version: VERSION,
            encrypted,
            seq,
        }));
    }

    fn send(&mut self, kind: &str, payload: &impl Serialize) {
        let Some((key, _)) = self.keys else { return };
        self.sent += 1;
        let payload = crypto::seal(&key, kind, self.sent, &json(payload));
        self.push(kind, payload, true, self.sent);
    }

    fn prove(&mut self, kind: &str, phase: &str, secret: &Key) {
        let (Some(peer), Some(transcript)) = (self.peer.clone(), self.transcript) else {
            return;
        };
        let device_id = self.material.device.clone();
        let proof = Claim {
            phase,
            role: self.role(),
            from: &device_id,
            to: &peer,
            transcript: &transcript,
        }
        .prove(secret);
        self.send(kind, &Proof { device_id, proof });
    }

    fn proves(&self, phase: &str, secret: &Key, payload: &Proof) -> bool {
        let (Some(peer), Some(transcript)) = (&self.peer, &self.transcript) else {
            return false;
        };
        let claim = Claim {
            phase,
            role: self.role().other(),
            from: peer,
            to: &self.material.device,
            transcript,
        };
        payload.device_id == *peer && claim.check(secret, &payload.proof)
    }

    pub fn send_info(&mut self, info: &DeviceInfo) {
        if self.connected {
            self.send(kind::INFO, info);
        }
    }

    /// Falso se è troppo lungo per passare.
    pub fn send_playback(&mut self, message: &SyncMessage) -> bool {
        let bytes = json(message).into_bytes();
        let fits = bytes.len() <= wire::MAX_PLAYBACK;
        if fits {
            for chunk in wire::split(&bytes) {
                self.send(kind::PLAYBACK, &chunk);
            }
        }
        fits
    }

    pub fn ping(&mut self) {
        if self.connected {
            self.send(kind::PING, &Ping { t: self.now });
        }
    }

    pub fn say_bye(&mut self) {
        if self.connected {
            self.send(kind::BYE, &Bye::default());
        }
    }

    pub fn refuse(&mut self, why: Refusal) {
        let reason = why.name().to_string();
        self.send(
            kind::RESULT,
            &AuthResult {
                accepted: false,
                reason,
            },
        );
    }

    // ---- Tempo ----

    pub fn set_now(&mut self, now: i64) {
        self.now = now;
    }

    /// È passato troppo tempo: il collegamento va chiuso.
    pub fn is_expired(&self) -> bool {
        if self.connected {
            self.now - self.last_heard > SILENCE || self.now >= self.assembly_deadline
        } else {
            self.now >= self.deadline
        }
    }

    // ---- Ricevere ----

    /// `stored` dà il segreto salvato per un dispositivo.
    pub fn receive(&mut self, text: &str, stored: impl Fn(&str) -> Option<Key>) -> Steps {
        check(text.len() <= MAX_FRAME, tr("message too long"))?;
        let envelope: Envelope = read(text)?;
        check(envelope.version == VERSION, "versione diversa")?;
        let clear = matches!(envelope.kind.as_str(), kind::COMMIT | kind::HELLO);
        if clear {
            check(
                !envelope.encrypted && envelope.seq == 0,
                "presentazione strana",
            )?;
            return if envelope.kind == kind::COMMIT {
                self.on_commit(read(&envelope.payload)?)
            } else {
                self.on_hello(&read(&envelope.payload)?)
            };
        }
        check(
            envelope.encrypted && envelope.seq > 0,
            tr("unencrypted message"),
        )?;
        if envelope.seq <= self.received {
            // Ripetuto: si butta e basta.
            return Ok(Vec::new());
        }
        let (_, key) = self.keys.ok_or(Violation(tr("encrypted too early")))?;
        let payload = crypto::open(&key, &envelope.kind, envelope.seq, &envelope.payload)
            .ok_or(Violation("messaggio falso"))?;
        (self.received, self.last_heard) = (envelope.seq, self.now);
        self.on_secret(&envelope.kind, &payload, stored)
    }

    fn on_commit(&mut self, commit: Commit) -> Steps {
        check(self.commit.is_none(), "impronta ripetuta")?;
        self.check_peer(commit.version, &commit.role, &commit.device_id)?;
        let good = crypto::decode(&commit.commitment).is_some_and(|c| c.len() == 32);
        check(good, tr("invalid fingerprint"))?;
        self.commit = Some(commit);
        let hello = Hello {
            version: VERSION,
            role: self.role().name().into(),
            device_id: self.material.device.clone(),
            nonce: crypto::encode(&self.material.nonce),
            public_key: crypto::encode(&self.material.public),
        };
        self.send_plain(kind::HELLO, &hello);
        Ok(Vec::new())
    }

    fn check_peer(&self, version: i32, role: &str, device: &str) -> Result<(), Violation> {
        let good = version == VERSION
            && role == self.role().other().name()
            && crate::net::is_device_id(device)
            && device != self.material.device
            && self.expected.as_deref().is_none_or(|e| e == device);
        check(good, "dispositivo inatteso")
    }

    fn on_hello(&mut self, hello: &Hello) -> Steps {
        check(self.peer.is_none(), "presentazione ripetuta")?;
        let commit = self
            .commit
            .as_ref()
            .ok_or(Violation(tr("key before the fingerprint")))?;
        self.check_peer(hello.version, &hello.role, &hello.device_id)?;
        check(hello.device_id == commit.device_id, tr("someone else's fingerprint"))?;
        let bytes = |text| crypto::decode(text).ok_or(Violation("chiave illeggibile"));
        let peer = Material {
            role: self.role().other(),
            device: hello.device_id.clone(),
            nonce: bytes(&hello.nonce)?,
            public: bytes(&hello.public_key)?,
        };
        check(
            peer.matches(&commit.commitment),
            "chiave diversa dall'impronta",
        )?;
        let shared = self.private.take().and_then(|p| p.agree(&peer.public));
        let shared = shared.ok_or(Violation(tr("invalid key")))?;
        let transcript = crypto::transcript(&self.material, &peer);
        self.keys = Some((
            crypto::traffic_key(&shared, &transcript, self.role()),
            crypto::traffic_key(&shared, &transcript, self.role().other()),
        ));
        self.secret = crypto::pair_secret(&shared, &transcript);
        self.transcript = Some(transcript);
        self.peer = Some(peer.device);
        Ok(vec![Step::Known])
    }

    /// Dice che account c'è qui e se ci si conosce già.
    pub fn identify(&mut self, saved: Option<Key>) {
        self.saved = saved;
        self.local = Identity {
            fingerprint: self.account.fingerprint(),
            account_proof: String::new(),
            anonymous: self.account == Account::Anonymous,
            resolved: self.account != Account::Unresolved,
            has_pair: saved.is_some(),
            supports_code_pairing: true,
            any_account: true,
        };
        let local = self.local.clone();
        self.send(kind::IDENTITY, &local);
    }

    fn on_secret(
        &mut self,
        kind: &str,
        payload: &str,
        stored: impl Fn(&str) -> Option<Key>,
    ) -> Steps {
        let pairing = matches!(
            kind,
            kind::IDENTITY
                | kind::PROOF
                | kind::REQUEST
                | kind::APPROVE
                | kind::PAIRED
                | kind::RESULT
        );
        if kind != kind::BYE {
            check(pairing != self.connected, "messaggio nel momento sbagliato")?;
        }
        let needs_identity = pairing && !matches!(kind, kind::IDENTITY | kind::RESULT);
        check(
            !needs_identity || self.remote.is_some(),
            tr("pairing before identity"),
        )?;
        match kind {
            kind::IDENTITY => self.on_identity(read(payload)?),
            kind::PROOF => self.on_proof(&read(payload)?, stored),
            kind::REQUEST => self.on_request(&read(payload)?),
            kind::APPROVE => self.on_approve(&read(payload)?),
            kind::PAIRED => self.on_paired(&read(payload)?),
            kind::RESULT => {
                let result: AuthResult = read(payload)?;
                check(!result.accepted, tr("unexpected answer"))?;
                Ok(vec![Step::Refused(Refusal::from_name(&result.reason))])
            }
            kind::INFO => {
                let info: DeviceInfo = read(payload)?;
                check(
                    Some(&info.device_id) == self.peer.as_ref(),
                    tr("someone else's data"),
                )?;
                self.playback = info.playback_version == wire::PLAYBACK_VERSION;
                Ok(vec![Step::Info(info)])
            }
            kind::PLAYBACK => {
                check(self.playback, tr("listening before data"))?;
                let message = self
                    .assembler
                    .accept(&read(payload)?)
                    .map_err(|()| Violation(tr("pieces don't add up")))?;
                if !self.assembler.is_pending() {
                    self.assembly_deadline = i64::MAX;
                } else if self.assembly_deadline == i64::MAX {
                    self.assembly_deadline = self.now + ASSEMBLY;
                }
                Ok(message
                    .map(|m| Step::Playback(Box::new(m)))
                    .into_iter()
                    .collect())
            }
            kind::PING => {
                let ping: Ping = read(payload)?;
                self.send(kind::PONG, &ping);
                Ok(Vec::new())
            }
            kind::PONG => Ok(Vec::new()),
            kind::BYE => Ok(vec![Step::Bye]),
            _ => Err(Violation(tr("unknown message"))),
        }
    }

    fn on_identity(&mut self, peer: Identity) -> Steps {
        check(self.remote.is_none(), tr("repeated identity"))?;
        // Fra due Kalulu l'account non conta; Meld e le versioni vecchie vogliono lo stesso.
        let refusal = if peer.any_account && peer.supports_code_pairing {
            None
        } else if !self.local.resolved || !peer.resolved {
            Some(Refusal::UnknownAccount)
        } else {
            // Le versioni di Meld senza codice provavano l'account con i cookie: qui non si accettano.
            let same = peer.anonymous == self.local.anonymous
                && peer.fingerprint == self.local.fingerprint
                && peer.supports_code_pairing;
            (!same).then_some(Refusal::OtherAccount)
        };
        if let Some(refusal) = refusal {
            self.refuse(refusal);
            return Ok(vec![Step::Refused(refusal)]);
        }
        let hello = self.transcript.ok_or(Violation(tr("identity too early")))?;
        let transcript = crypto::pairing_transcript(&hello, self.role(), &self.local, &peer);
        self.secret = crypto::pair_secret(&self.secret, &transcript);
        self.transcript = Some(transcript);
        let known = self.saved.filter(|_| peer.has_pair);
        self.remote = Some(peer);
        if let Some(saved) = known {
            self.proof_sent = true;
            self.prove(kind::PROOF, "reconnect", &saved);
            return Ok(Vec::new());
        }
        if self.incoming {
            return Ok(Vec::new());
        }
        if !self.may_pair {
            return Ok(vec![Step::Refused(Refusal::NotPaired)]);
        }
        let secret = self.secret;
        self.prove(kind::REQUEST, "pair-request", &secret);
        Ok(self.ask())
    }

    fn ask(&mut self) -> Vec<Step> {
        self.asked = true;
        self.deadline = self.now + PAIRING;
        vec![Step::Code {
            code: crypto::code(&self.secret),
            ask: true,
        }]
    }

    fn on_proof(&mut self, proof: &Proof, stored: impl Fn(&str) -> Option<Key>) -> Steps {
        check(self.proof_sent && !self.asked, tr("unexpected proof"))?;
        // Nel frattempo il dispositivo può essere stato dimenticato.
        let now = self.peer.as_deref().and_then(stored);
        let secret = self.saved.filter(|s| now == Some(*s));
        if !secret.is_some_and(|s| self.proves("reconnect", &s, proof)) {
            self.refuse(Refusal::NotPaired);
            return Ok(vec![Step::Refused(Refusal::NotPaired)]);
        }
        Ok(self.connect())
    }

    fn connect(&mut self) -> Vec<Step> {
        self.connected = true;
        self.last_heard = self.now;
        vec![Step::Connected]
    }

    fn on_request(&mut self, proof: &Proof) -> Steps {
        let good = self.incoming
            && !self.asked
            && !self.proof_sent
            && self.proves("pair-request", &self.secret, proof);
        check(good, tr("invalid request"))?;
        Ok(self.ask())
    }

    /// Chi è qui ha confrontato il codice e dice di sì.
    pub fn approve(&mut self) -> Vec<Step> {
        if !self.asked || self.approved {
            return Vec::new();
        }
        self.approved = true;
        let secret = self.secret;
        self.prove(kind::APPROVE, "pair-approve", &secret);
        let mut steps = vec![Step::Code {
            code: crypto::code(&secret),
            ask: false,
        }];
        steps.extend(self.save_if_agreed());
        steps
    }

    fn save_if_agreed(&self) -> Option<Step> {
        (self.approved && self.peer_approved && !self.committed).then_some(Step::Save(self.secret))
    }

    fn on_approve(&mut self, proof: &Proof) -> Steps {
        let good =
            self.asked && !self.peer_approved && self.proves("pair-approve", &self.secret, proof);
        check(good, tr("invalid confirmation"))?;
        self.peer_approved = true;
        Ok(self.save_if_agreed().into_iter().collect())
    }

    /// L'abbinamento è salvato qui: si aspetta che lo sia anche dall'altra parte.
    pub fn saved(&mut self) -> Vec<Step> {
        self.committed = true;
        let secret = self.secret;
        self.prove(kind::PAIRED, "pair-commit", &secret);
        self.connect_if_saved()
    }

    fn connect_if_saved(&mut self) -> Vec<Step> {
        if self.committed && self.peer_committed && !self.connected {
            self.connect()
        } else {
            Vec::new()
        }
    }

    fn on_paired(&mut self, proof: &Proof) -> Steps {
        let good = self.peer_approved
            && !self.peer_committed
            && self.proves("pair-commit", &self.secret, proof);
        check(good, tr("invalid save"))?;
        self.peer_committed = true;
        Ok(self.connect_if_saved())
    }

    /// Il segreto salvato qui che l'altro non ha mai confermato: va tolto.
    pub fn unconfirmed(&self) -> Option<Key> {
        (self.committed && !self.connected).then_some(self.secret)
    }
}

fn json(value: &impl Serialize) -> String {
    serde_json::to_string(value).unwrap_or_default()
}
