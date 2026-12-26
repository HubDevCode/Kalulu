import SwiftUI

/// Una riga delle impostazioni. Come in `prefs.rs`: qui si descrivono, `PrefsPage` le disegna coi comandi di iOS.
struct Setting: Identifiable {
    enum Kind {
        case toggle
        case choice([String])
        case slider(ClosedRange<Double>, step: Double, shown: (Double) -> String)
        case link
        case field
        case info(String)
        /// Con la domanda da fare prima, se serve.
        case action(ask: String?, @MainActor (Acts) -> Void)
        case seeds, icons, preview
    }

    let id: String
    let title: String
    var note = ""
    var kind: Kind
    var icon: String?
    var enabled: (Prefs) -> Bool = { _ in true }

    static func toggle(_ id: String, _ title: String, _ note: String = "") -> Setting { Setting(id: id, title: title, note: note, kind: .toggle) }
    static func choice(_ id: String, _ title: String, _ options: [String], _ note: String = "") -> Setting { Setting(id: id, title: title, note: note, kind: .choice(options)) }
    static func link(_ id: String, _ title: String, _ note: String = "", icon: String? = nil) -> Setting { Setting(id: id, title: title, note: note, kind: .link, icon: icon) }
    static func field(_ id: String, _ title: String, _ note: String = "") -> Setting { Setting(id: id, title: title, note: note, kind: .field) }
    static func info(_ title: String, _ note: String = "", _ shown: String = "") -> Setting { Setting(id: "info:" + title, title: title, note: note, kind: .info(shown)) }

    static func slider(_ id: String, _ title: String, _ range: ClosedRange<Double>, _ step: Double, _ note: String = "", _ shown: @escaping (Double) -> String) -> Setting {
        Setting(id: id, title: title, note: note, kind: .slider(range, step: step, shown: shown))
    }

    static func action(_ id: String, _ title: String, _ note: String = "", ask: String? = nil, _ act: @MainActor @escaping (Acts) -> Void) -> Setting {
        Setting(id: id, title: title, note: note, kind: .action(ask: ask, act))
    }

    /// Si può toccare solo se l'altra è accesa.
    func when(_ other: String, is value: Bool = true) -> Setting {
        var row = self
        row.enabled = { $0.flag(other) == value }
        return row
    }
}

/// Che cosa può toccare un'azione.
@MainActor
struct Acts {
    let prefs: Prefs
    let nav: Nav
    let player: Player
    let library: Library
    let open: OpenURLAction
}

struct SettingGroup: Identifiable {
    let id: String
    var note = ""
    let rows: [Setting]

    init(_ title: String, note: String = "", _ rows: [Setting]) { (self.id, self.note, self.rows) = (title, note, rows) }
}

struct SettingPage {
    let title: String
    let groups: [SettingGroup]
}

/// Tutte le pagine, coi nomi di quelle di Android e computer. Manca solo ciò che su iPhone non esiste.
@MainActor
enum Settings {
    private static let later = tr("This arrives with the engine")
    private static func soon(_ id: String, _ title: String, _ note: String = "", ask: String? = nil) -> Setting {
        .action(id, title, note, ask: ask) { $0.nav.say(later) }
    }

    static let root: [(title: String, pages: [Setting])] = [
        (tr("Interface"), [
            .link("appearance", tr("Appearance"), tr("Theme, font and player look"), icon: "paintpalette.fill"),
            .link("spots", tr("Side menu and top icons"), tr("Choose the menu items and up to 3 icons on Home"), icon: "sidebar.left"),
            .link("content", tr("Content"), tr("Language, feed, browsing"), icon: "globe"),
        ]),
        (tr("Playback"), [
            .link("player", tr("Player and audio"), tr("Audio, transitions, queue"), icon: "play.circle.fill"),
            .link("lyrics", tr("Lyrics"), tr("Finding and translating lyrics"), icon: "quote.bubble.fill"),
        ]),
        (tr("Privacy and security"), [.link("privacy", tr("Privacy"), tr("History, blocklists"), icon: "hand.raised.fill")]),
        (tr("Storage and data"), [
            .link("storage", tr("Storage"), tr("Cache, downloads"), icon: "internaldrive.fill"),
            .link("backup", tr("Backup and restore"), tr("Backups and imports"), icon: "arrow.clockwise.icloud.fill"),
        ]),
        (tr("App and about"), [
            .link("services", tr("Connected services"), tr("Spotify, Discord, scrobbling and more"), icon: "link"),
            .link("about", tr("About"), tr("Version, diagnostics"), icon: "info.circle.fill"),
        ]),
    ]

    private static let sizes = ["360p", "720p", "1080p", tr("Original")]
    private static let heights = [tr("Automatic"), "2160p", "1440p", "1080p", "720p", "480p"]
    private static let limits = [tr("Off"), "256 MB", "512 MB", "1 GB", "2 GB", "4 GB", "8 GB", tr("Unlimited")]
    private static let languages = [tr("Italian"), tr("English"), tr("Spanish"), tr("French"), tr("German"), tr("Portuguese"), tr("Dutch"), tr("Polish"), tr("Romanian"), tr("Turkish"), tr("Russian"), tr("Japanese"), tr("Korean"), tr("Chinese")]
    private static let countries = [tr("System default"), tr("Italy"), "Argentina", "Australia", tr("Austria"), tr("Belgium"), tr("Brazil"), tr("Canada"), tr("South Korea"), tr("France"), tr("Germany"), tr("Japan"), "India", tr("Ireland"), tr("Mexico"), tr("Netherlands"), tr("Poland"), tr("Portugal"), tr("United Kingdom"), tr("Romania"), tr("Spain"), tr("United States"), tr("Switzerland"), tr("Turkey")]

    static func page(_ id: String) -> SettingPage { pages[id] ?? SettingPage(title: id, groups: []) }

    /// Una riga da mostrare altrove, come nella configurazione iniziale.
    static func row(_ id: String) -> Setting? { byId[id] }
    private static let byId = Dictionary(pages.values.flatMap(\.groups).flatMap(\.rows).map { ($0.id, $0) }) { first, _ in first }

    /// Tutto ciò che si può cercare, con la pagina in cui sta.
    static let all: [(page: String, row: Setting)] = pages.sorted { $0.key < $1.key }.flatMap { page in
        page.value.groups.flatMap(\.rows).map { (page.key, $0) }
    }

    private static let pages: [String: SettingPage] = [
        "appearance": pageAppearance,
        "player-style": pagePlayerStyle,
        "artwork": pageArtwork,
        "mini-player": pageMiniPlayer,
        "content": pageContent,
        "player": pagePlayer,
        "lyrics": pageLyrics,
        "privacy": pagePrivacy,
        "blocked-songs": pageBlockedSongs,
        "blocked-artists": pageBlockedArtists,
        "hidden-home": pageHiddenHome,
        "storage": pageStorage,
        "backup": pageBackup,
        "services": pageServices,
        "s:spotify": pageSSpotify,
        "s:netease": pageSNetease,
        "s:qq": pageSQq,
        "s:discord": pageSDiscord,
        "s:scrobble": pageSScrobble,
        "s:connect": pageSConnect,
        "s:together": pageSTogether,
        "about": pageAbout,
    ]

    private static let pageAppearance: SettingPage = SettingPage(title: tr("Appearance"), groups: [
        SettingGroup(tr("Theme"), [
            .choice("mode", tr("Theme mode"), [tr("Automatic"), tr("Light"), tr("Dark"), tr("Pure black")]),
            Setting(id: "app-icon", title: tr("App icon"), kind: .icons),
            .toggle("material-you", "Material You", tr("Use a generated Material color scheme")),
            .toggle("dynamic", tr("Colors from the song's cover"), tr("Replace the app's colors with those of the current song's cover, when available")).when("material-you"),
            Setting(id: "seed", title: tr("Theme color"), note: tr("Choose the color used to generate the app's palette"), kind: .seeds).when("material-you", is: false),
            .choice("palette", tr("Palette style"), [tr("Dynamic"), tr("Soft"), tr("Vibrant"), tr("Expressive"), tr("Rainbow"), tr("Fruit salad"), tr("Monochrome"), tr("Neutral"), tr("Content")], tr("Change how the app combines the colors generated for the theme")),
            .toggle("rounder", tr("Interface improvements"), tr("Rounder covers")),
        ]),
        SettingGroup(tr("Miscellaneous"), [
            .toggle("long-titles", tr("Multi-line song titles"), tr("Let long song titles in lists wrap up to 3 lines instead of being cut off")),
            .choice("columns", tr("Library grid columns"), [tr("Automatic"), "2", "3", "4", "5"], tr("Number of columns in the library grid")),
            .choice("first-page", tr("Default start tab"), [tr("Home"), tr("Search"), tr("Library")], tr("Choose the tab that opens with the app")),
            .toggle("recap", tr("Year recap on Home"), tr("The card that opens Kalulu Wrapped")),
        ]),
        SettingGroup(tr("Player"), [
            .link("player-style", tr("Player style"), tr("Player, cover, backgrounds, slider, button colors")),
            .link("artwork", tr("Cover"), tr("Canvas, animated covers, video sources and quality")),
            .link("mini-player", tr("Mini player"), tr("Layout, covers and playback buttons")),
        ]),
        SettingGroup(tr("Gestures on songs"), [
            .slider("swipe", tr("Swipe sensitivity"), 0...100, 1, tr("Adjust how easily a swipe changes song")) { "\(Int($0))%" },
            .toggle("swipe-cover", tr("Swipe the cover to change song")),
        ]),
    ])

    private static let pagePlayerStyle: SettingPage = SettingPage(title: tr("Player style"), groups: [
        SettingGroup(tr("Layout"), [
            .choice("cover", tr("Cover or vinyl"), [tr("Cover"), tr("Vinyl")], tr("How the current song looks")),
            .toggle("cover-zoom", tr("Enlarge the cover on tap"), tr("Tap it and it opens large in the center, tilting with the light moving across it")),
            .toggle("cast-button", tr("Cast button"), tr("Show the devices button in the player")),
            .toggle("square-play", tr("Rounded rectangular Play button")),
            .toggle("mono", tr("Monochrome player controls"), tr("Use white buttons in dark mode and black ones in light mode instead of the theme colors")),
        ]),
        SettingGroup(tr("Background"), [
            .choice("backdrop", tr("Background"), [tr("Gradient"), tr("Blurred cover"), tr("Liquid"), tr("Solid color")]),
            .choice("show-style", tr("Visualizer style"), VisualizerPage.styles),
            .choice("show-palette", tr("Visualizer colors"), VisualizerPage.palettes),
        ]),
        SettingGroup(tr("Progress bar"), [
            .choice("slider", tr("Slider style"), [tr("Wavy"), tr("Straight")]),
            .slider("thickness", tr("Slider thickness"), 2...10, 1) { "\(Int($0))" },
        ]),
    ])

    private static let pageArtwork: SettingPage = SettingPage(title: tr("Cover"), groups: [
        SettingGroup(tr("Playback"), [
            .toggle("canvas", "Canvas", tr("Play Spotify and YouTube Canvas videos behind the open player when available. Needs more storage and data")),
            .choice("canvas-height", tr("YouTube canvas quality"), heights).when("canvas"),
            .toggle("covers", tr("Animated covers"), tr("Show animated covers from Apple Music when available. Needs more storage and data")),
            .choice("cover-size", tr("Animated cover quality"), sizes).when("covers"),
        ]),
        SettingGroup(tr("Artists"), [
            .toggle("artist-images", tr("Apple Music artist images"), tr("Use high-resolution Apple Music profile images on artist pages")),
            .toggle("artist-videos", tr("Apple Music artist profile videos"), tr("Play animated Apple Music profile videos on artist pages when available")),
        ]),
        SettingGroup(tr("Music videos"), [
            .toggle("videos", tr("Play music videos"), tr("Show the video for songs that have one (uses more data)")),
            .choice("video-height", tr("Music video quality"), heights).when("videos"),
        ]),
    ])

    private static let pageMiniPlayer: SettingPage = SettingPage(title: tr("Mini player"), groups: [
        SettingGroup(tr("Style"), [
            .choice("mini-kind", tr("Mini player type"), [tr("Expressive"), tr("Modern"), "Vintage"]),
            .toggle("mini-cookie", tr("Cookie-shaped cover")),
            .toggle("mini-spin", tr("Spin the cookie shape while playing")).when("mini-cookie"),
            .toggle("mini-ring", tr("Progress ring on the cover"), tr("Show playback progress around the cover in the mini player")),
        ]),
        SettingGroup(tr("Controls"), [
            .toggle("mini-tap", tr("Tap the cover to play or pause")),
            .toggle("mini-key-previous", tr("Back")), .toggle("mini-key-play", tr("Play/Pause button")),
            .toggle("mini-key-next", tr("Next")), .toggle("mini-key-like", tr("Like")),
        ]),
    ])

    private static let pageContent: SettingPage = SettingPage(title: tr("Content"), groups: [
        SettingGroup(tr("Language and region"), [
            .action("app-language", tr("App language"), tr("iOS keeps it in its own Settings")) { acts in
                if let url = URL(string: UIApplication.openSettingsURLString) { acts.open(url) }
            },
            .choice("content-language", tr("Default content language"), [tr("System default")] + languages),
            .choice("content-country", tr("Default country"), countries),
        ]),
        SettingGroup(tr("Content filters"), [
            .toggle("hide-explicit", tr("Hide explicit content"), tr("Hide explicit songs from browsing, search and playback")).when("explicit-only", is: false),
            .toggle("explicit-only", tr("Explicit songs only"), tr("Hide songs not marked as explicit")).when("hide-explicit", is: false),
            .toggle("hide-ai", tr("Hide AI-generated music"), tr("Uses a public list of known artists")),
            .toggle("hide-videos", tr("Hide video songs"), tr("Hide the video version of songs in search and playlists")),
            .toggle("hide-other", tr("Hide non-music videos"), tr("Keep official music videos and hide other video content, such as vlogs and trailers")),
            .toggle("hide-short", tr("Hide short songs"), tr("Hide previews, Shorts audio and other songs shorter than the chosen length")),
            .slider("shortest", tr("Minimum song length"), 15...180, 5) { "\(Int($0)) s" }.when("hide-short"),
            .toggle("hide-podcasts", tr("Hide podcasts"), tr("Hide podcasts and episodes while browsing, searching and playing")),
        ]),
        SettingGroup(tr("Share"), [.choice("song-link", tr("Song links"), ["YouTube Music", "song.link"], tr("song.link opens a page with the song on other music services. Podcast episodes always use YouTube Music"))]),
        SettingGroup(tr("Automatic playlists"), note: tr("The playlists Kalulu shows in your library by itself."), [
            .toggle("show-liked", tr("Liked songs")), .toggle("show-downloaded", tr("Downloaded songs")), .toggle("show-top", tr("My top 100")),
            .toggle("show-cached", tr("Cache"), tr("Songs you've already heard, ready to play again")),
            .toggle("show-uploaded", tr("Uploaded"), tr("Songs you uploaded to YouTube Music")),
        ]),
    ])

    private static let pagePlayer: SettingPage = SettingPage(title: tr("Player and audio"), groups: [
        SettingGroup(tr("General"), [
            .choice("quality", tr("Audio quality"), [tr("Low"), tr("Automatic"), tr("High")], tr("Higher quality uses more data and storage")),
            .toggle("sponsor", "SponsorBlock (podcast)", tr("Skip sponsors, self-promotion and interaction reminders in podcast episodes only")),
            .toggle("sponsor-music", tr("SponsorBlock on songs too"), tr("Also skip the non-music parts of music videos. Requires SponsorBlock (podcast) to be on")).when("sponsor"),
            .toggle("skip-silence", tr("Skip silence"), tr("Speeds through the silent parts of songs")),
            .toggle("keep-paused", tr("Stay paused when changing song"), tr("Stays paused when you skip or pick another song on this device")),
            .toggle("skip-error", tr("Skip on error"), tr("Keep playing when a song can't be played")),
            .toggle("podcast-skip", tr("Seek in podcasts when skipping"), tr("In episodes, Next and Previous move playback by the chosen amount. Hold the button to change episode")),
            .action("tempo", tr("Speed and pitch")) { $0.nav.sheet = .tempo },
        ]),
        SettingGroup(tr("Sound"), [
            .toggle("loudness", tr("Audio normalization"), tr("Evens out the volume between songs to avoid big differences")),
            .choice("level", tr("Volume level"), [tr("Low"), tr("Balanced"), tr("High"), tr("Aggressive")], tr("Sets the target loudness when audio normalization is on")).when("loudness"),
            .action("open-equalizer", tr("Equalizer"), tr("Audio presets, frequency bands and profiles")) { $0.nav.open(.equalizer) },
        ]),
        SettingGroup(tr("Transitions between songs"), [
            .choice("mix", tr("Transitions between songs"), [tr("None"), "DJ Mixer", tr("Crossfade")]),
            .slider("crossfade", tr("Crossfade length"), 1...12, 1) { "\(Int($0)) s" },
            .toggle("gapless", tr("Gapless albums"), tr("Songs of the same album follow one another without a transition")),
            .action("open-dj", "DJ Mixer") { $0.nav.open(.dj) },
        ]),
        SettingGroup(tr("Queue"), [
            .toggle("restore-queue", tr("Restore queue on launch"), tr("Restore the last queue when the app opens")),
            .choice("resume", tr("If music was playing on exit"), [tr("Do nothing"), tr("Resume"), tr("Ask")], tr("Only applies if music was playing when the app closed")).when("restore-queue"),
            .toggle("keep-shuffle", tr("Persistent shuffle"), tr("Keep shuffle on when starting new songs or playlists")),
            .toggle("no-duplicates", tr("Avoid duplicate songs in the queue"), tr("When you add a song that's already queued, remove the earlier entry")),
            .toggle("autoplay", tr("Add similar songs automatically"), tr("Add similar songs automatically when the queue is about to end")),
            .toggle("remember-order", tr("Remember shuffle and repeat"), tr("Keep the shuffle and repeat settings when you reopen the app")),
            .toggle("download-likes", tr("Download automatically when you like")),
            .toggle("download-saved", tr("Download saved albums and playlists automatically")),
        ]),
        SettingGroup(tr("Miscellaneous"), [
            .toggle("bluetooth", tr("Resume on Bluetooth connection"), tr("Resumes paused playback when a Bluetooth audio device connects while the player is active")),
            .toggle("pause-on-mute", tr("Pause when muted"), tr("Pauses playback when the volume is at zero and resumes it when it comes back")),
            .choice("awake", tr("Keep the screen on"), [tr("Never"), tr("Player"), tr("Lyrics"), tr("Lyrics + Player")], tr("Choose whether the player or the lyrics keep the screen on")),
        ]),
    ])

    private static let pageLyrics: SettingPage = SettingPage(title: tr("Lyrics"), groups: [
        SettingGroup("", [Setting(id: "w:lyrics", title: tr("Lyrics preview"), kind: .preview)]),
        SettingGroup(tr("Lyrics behavior"), [
            .toggle("prefer-words", tr("Prefer word-by-word lyrics"), tr("Look for word timings in the enabled sources before using line-synced or unsynced lyrics")),
            .slider("offset", tr("Global lyrics offset"), -2000...2000, 50, tr("Added to each song's own adjustment. Positive values show the lyrics earlier, negative ones later")) { "\(Int($0)) ms" },
            .toggle("tap-seek", tr("Tap the lyrics to seek"), tr("When on, the app jumps to the start of the line you tap")),
            .toggle("auto-scroll", tr("Auto-scroll lyrics"), tr("Scroll synced lyrics automatically during playback")),
            .toggle("line-shown", tr("Current lyrics line"), tr("Show the current lyrics line in the player")),
            .toggle("line-above", tr("Lyrics above the cover"), tr("Show the current line above the album cover instead of below")).when("line-shown"),
            .toggle("lyrics-label", tr("\"Lyrics\" label in the player"), tr("Show the word above the line at the bottom of the player")),
        ]),
        SettingGroup(tr("Display"), [
            .choice("ink", tr("Lyrics color"), [tr("Theme color"), tr("Neutral")]),
            .choice("effect", tr("Word-by-word animation"), ["Apple Music", tr("Tight"), tr("Expressive"), tr("Simple"), tr("None")]),
            .slider("size", tr("Text size"), 16...60, 1) { "\(Int($0))" },
            .slider("spacing", tr("Line spacing"), 1...2.5, 0.1) { String(format: "%.1f×", $0) },
            .toggle("echo", tr("Always show background vocals"), tr("Keep background vocals visible when the main line isn't active")),
            .toggle("blur", tr("Progressive lyrics blur"), tr("Gradually blur the lines toward the edges and keep the current one sharp")),
            .toggle("brighter", tr("Brighter"), tr("Make the lyrics brighter")),
            .choice("align", tr("Lyrics alignment"), [tr("Left"), tr("Center"), tr("Right")]),
            .toggle("sides", tr("Align lyrics by singer"), tr("Use the singers' roles to align the lines, choirs included")),
        ]),
        SettingGroup(tr("Translate"), [
            .toggle("translate", tr("Translate lyrics"), tr("Show the lyrics in your language below the original words")),
            .choice("language", tr("Target language"), languages).when("translate"),
            .choice("engine", tr("Provider"), [tr("Google Translate"), "DeepL", tr("DeepL with API key"), tr("AI model")], tr("Choose the service that translates the lyrics")).when("translate"),
            .toggle("romanize", tr("Romanization"), tr("Show the pronunciation in Latin letters below the original lines")),
            .toggle("captions", tr("YouTube subtitles"), tr("Used when no source has the song")),
            .toggle("retime", tr("Adapt timing to music videos"), tr("Shifts the lines when the video has a longer intro than the song")),
        ]),
    ])

    private static let pagePrivacy: SettingPage = SettingPage(title: tr("Privacy"), groups: [
        SettingGroup(tr("Listening history"), [
            .toggle("pause-history", tr("Pause listening history"), tr("Songs don't go into history and statistics")),
            .slider("history-seconds", tr("History threshold"), 5...60, 5, tr("Minimum playback time before saving to history")) { "\(Int($0)) s" },
            .toggle("report", tr("Report plays to YouTube Music"), tr("With your account connected, recommendations follow your taste")),
            soon("clear-history", tr("Clear listening history"), ask: tr("This removes all history from this phone and can't be undone.")),
        ]),
        SettingGroup(tr("Search history"), [
            .toggle("pause-searches", tr("Pause search history")),
            .toggle("hide-searches", tr("Hide “From recent searches”")),
            soon("clear-searches", tr("Clear search history"), tr("Remove saved searches from this device"), ask: tr("This removes all saved searches and can't be undone.")),
        ]),
        SettingGroup(tr("Blocklists"), [
            .link("blocked-songs", tr("Blocked songs"), tr("Restore songs marked “Don't like” or blocked")),
            .link("blocked-artists", tr("Blocked artists"), tr("Artists left out of queues, recommendations and statistics")),
            .link("hidden-home", tr("Hidden from Home"), tr("Show artists and podcasts hidden from Home again")),
        ]),
    ])

    private static let pageBlockedSongs: SettingPage = SettingPage(title: tr("Blocked songs"), groups: [SettingGroup("", [.info(tr("There's nothing here"))])])

    private static let pageBlockedArtists: SettingPage = SettingPage(title: tr("Blocked artists"), groups: [SettingGroup("", [.info(tr("There's nothing here"))])])

    private static let pageHiddenHome: SettingPage = SettingPage(title: tr("Hidden from Home"), groups: [SettingGroup("", [.info(tr("There's nothing here"))])])

    private static let pageStorage: SettingPage = SettingPage(title: tr("Storage"), groups: [
        SettingGroup("", [.info(tr("Space used by Kalulu"), tr("Downloads, song cache, images and videos"), "486 MB")]),
        SettingGroup(tr("Downloads"), [.info(tr("Downloaded songs"), tr("Managed from the Downloaded page"), "214 MB")]),
        SettingGroup(tr("Song cache"), [.choice("audio-cache", tr("Maximum size"), limits), soon("clear-audio", tr("Clear song cache"), ask: tr("Songs you played recently will have to be downloaded again. Your downloads stay."))]),
        SettingGroup(tr("Image cache"), [.choice("image-cache", tr("Maximum size"), limits), soon("clear-images", tr("Clear image cache"), ask: tr("Covers will be downloaded again when needed."))]),
        SettingGroup(tr("Animated covers and videos"), [.choice("film-cache", tr("Maximum size"), limits), soon("clear-films", tr("Clear animated covers and videos"), ask: tr("Clips will be downloaded again when needed."))]),
    ])

    private static let pageBackup: SettingPage = SettingPage(title: tr("Backup and restore"), groups: [
        SettingGroup(tr("Automatic backup"), [.choice("auto-backup", tr("Frequency"), [tr("Never"), tr("Daily"), tr("Weekly"), tr("Monthly")], tr("A copy in Kalulu's data folder, without account sign-ins"))]),
        SettingGroup(tr("Manual backup"), [
            soon("backup-make", tr("Create backup"), tr("Library, playlists, history and settings in a single file")),
            soon("backup-restore", tr("Restore backup"), tr("Meld's backups work too"), ask: tr("Your current library and settings will be replaced with those in the backup.")),
        ]),
        SettingGroup(tr("Import"), [.action("import", tr("Import playlists"), tr("From Spotify, YouTube and other services, or from a file")) { $0.nav.sheet = .importing }]),
    ])

    private static let pageServices: SettingPage = SettingPage(title: tr("Connected services"), groups: [
        SettingGroup("", [
            .link("s:spotify", "Spotify", tr("Not signed in"), icon: "music.note.list"),
            .link("s:netease", "NetEase Cloud Music", tr("Playlists and charts on Home, and its songs in search"), icon: "cloud.fill"),
            .link("s:qq", "QQ Music", tr("Playlists and charts on Home, and its songs in search"), icon: "music.quarternote.3"),
            .link("s:discord", "Discord", tr("Show the music you're playing on your Discord profile"), icon: "gamecontroller.fill"),
            .link("s:scrobble", "Scrobbling", "Last.fm, ListenBrainz", icon: "waveform.badge.plus"),
            .link("s:connect", "Device Connect", tr("Control Kalulu from your other devices"), icon: "laptopcomputer.and.iphone"),
            .link("s:together", "Listen Together", tr("Listen to music with your friends in real time."), icon: "person.2.fill"),
        ]),
    ])

    private static let pageSSpotify: SettingPage = SettingPage(title: "Spotify", groups: [
        SettingGroup(tr("Account"), [soon("spotify-in", tr("Connect account"), tr("Sign in to Spotify to find your playlists, albums and liked songs"))]),
        SettingGroup(tr("Home"), [
            .toggle("spotify-home", tr("Show Spotify on Home")), .toggle("spotify-only", tr("Spotify only")),
            .toggle("from-listening", tr("Mixes and picks from your listening")).when("spotify-home"),
        ]),
        SettingGroup(tr("Like"), [
            .toggle("push-likes", tr("Send likes to Spotify"), tr("What you like here is liked on Spotify too")),
            .toggle("pull-likes", tr("Get likes from Spotify"), tr("What you like on Spotify is liked here too")),
            .toggle("youtube-likes", tr("Sync with YouTube Music"), tr("With a Google account connected")),
        ]),
    ])

    private static let pageSNetease: SettingPage = china("netease", "NetEase Cloud Music")

    private static let pageSQq: SettingPage = china("qq", "QQ Music")

    private static let pageSDiscord: SettingPage = SettingPage(title: "Discord", groups: [
        SettingGroup(tr("Account"), [soon("discord-in", tr("Connect account"))]),
        SettingGroup("", [
            .toggle("discord-on", "Discord Rich Presence", tr("Show the music you're playing on your Discord profile")),
            .toggle("discord-artist", tr("Artist photo"), tr("Small, next to the cover")).when("discord-on"),
        ]),
    ])

    private static let pageSScrobble: SettingPage = SettingPage(title: "Scrobbling", groups: [
        SettingGroup(tr("Account"), [
            soon("add-lastfm", "Last.fm", tr("With username and password")), soon("add-listenbrainz", "ListenBrainz", tr("With your profile token")),
            soon("add-sonosphere", "Sonosphere", tr("With the token created in its settings")), soon("add-teal", "teal.fm", tr("With a Bluesky or AT Protocol account")),
        ]),
        SettingGroup("", [.toggle("now-playing", tr("Now playing"), tr("Also says what you're playing right now")), .slider("scrobble-at", tr("When a play counts"), 25...100, 5) { "\(Int($0))%" }]),
    ])

    private static let pageSConnect: SettingPage = SettingPage(title: "Device Connect", groups: [
        SettingGroup("", [.toggle("connect-on", tr("Control Kalulu from your other devices")), .action("open-devices", tr("Devices")) { $0.nav.sheet = .devices }]),
    ])

    private static let pageSTogether: SettingPage = SettingPage(title: "Listen Together", groups: [
        SettingGroup("", [
            .toggle("together-on", "Listen Together", tr("Listen to music with your friends in real time. Create a room to host, or join an existing one with a code")),
            .action("together-open", tr("Open the room"), tr("Create a room or join with a code")) { $0.nav.open(.together) },
            .field("nickname", tr("Username"), tr("How others see you")).when("together-on"),
            .toggle("together-approve", tr("Approve join requests automatically")).when("together-on"),
            .toggle("together-wishes", tr("Approve suggested songs automatically"), tr("Approve and queue song requests from guests automatically")).when("together-on"),
        ]),
        SettingGroup(tr("How it works"), [
            .info(tr("Create a room"), tr("Become the host")), .info(tr("Share the code"), tr("Send it to your friends: it works with Meld and Metrolist too")),
            .info(tr("Join with the code"), tr("Guests can join with the room code")), .info(tr("The host is in charge"), tr("Only the host can control playback; guests suggest songs")),
        ]),
    ])

    private static let pageAbout: SettingPage = SettingPage(title: tr("About"), groups: [
        SettingGroup("", [.info("Kalulu", tr("Free and open source. Rust rewrite of Meld"), "3.2.0")]),
        SettingGroup(tr("Support Kalulu"), [
            .action("donate", tr("Donate"), tr("Kalulu is free: if you like it, you can support it with GitHub Sponsors")) { acts in
                if let url = URL(string: "https://github.com/sponsors/HubDevCode") { acts.open(url) }
            },
        ]),
        SettingGroup(tr("Help"), [.action("setup", tr("Run the first setup again"), tr("Language, colors, player, Canvas, visualizer, lyrics, transitions and accounts")) { $0.nav.setup = true }]),
    ])

    private static func china(_ id: String, _ name: String) -> SettingPage {
        SettingPage(title: name, groups: [
            SettingGroup("", [
                .toggle(id + "-on", trf("Use %@", name), tr("Playlists and charts on Home, and its songs in search")),
                soon(id + "-in", tr("Connect account"), tr("Not needed to search. With it you get your playlists, and the songs you can play there")),
            ]),
        ])
    }
}
