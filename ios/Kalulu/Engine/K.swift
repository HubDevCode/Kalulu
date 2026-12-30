// Scritto da `ponte_swift.rs`: non si cambia a mano.
import Foundation
import Observation

/// Lo stato e i comandi del motore, coi nomi che hanno in tutto Kalulu.
enum K {
    enum Action: String, Codable, Hashable, Sendable, CaseIterable {
        case play = "play"
        case shuffle = "shuffle"
        case radio = "radio"
        case playNext = "play-next"
        case enqueue = "enqueue"
        case like = "like"
        case download = "download"
        case share = "share"
        case artist = "artist"
        case album = "album"
        case pin = "pin"
        case hide = "hide"
        case blockSong = "block-song"
        case blockArtist = "block-artist"
        case save = "save"
        case delete = "delete"
        case remove = "remove"
        case details = "details"
        case export = "export"
        case convert = "convert"
        case add = "add"
        case rename = "rename"
        case tempo = "tempo"
        case sleep = "sleep"
        case equalizer = "equalizer"
        case together = "together"
        case visualizer = "visualizer"
        case cover = "cover"
        case uncover = "uncover"
        case later = "later"
        case played = "played"
        case podcast = "podcast"
        case refresh = "refresh"
        case version = "version"
    }
    enum Aside: String, Codable, Hashable, Sendable, CaseIterable {
        case none = "none"
        case lyrics = "lyrics"
        case queue = "queue"
    }
    enum CoverStyle: String, Codable, Hashable, Sendable, CaseIterable {
        case rounded = "rounded"
        case vinyl = "vinyl"
    }
    enum Dialog: String, Codable, Hashable, Sendable, CaseIterable {
        case none = "none"
        case sleep = "sleep"
        case tempo = "tempo"
        case playlist = "playlist"
        case rename = "rename"
        case spotify = "spotify"
        case google = "google"
        case netease = "netease"
        case qqmusic = "qqmusic"
        case lastfm = "lastfm"
        case listenbrainz = "listenbrainz"
        case sonosphere = "sonosphere"
        case teal = "teal"
        case discord = "discord"
        case account = "account"
        case token = "token"
        case channels = "channels"
        case nickname = "nickname"
        case guest = "guest"
        case details = "details"
        case verses = "verses"
        case share = "share"
        case choice = "choice"
        case devices = "devices"
        case help = "help"
        case report = "report"
        case update = "update"
        case news = "news"
        case gift = "gift"
        case artists = "artists"
        case version = "version"
        case backup = "backup"
    }
    enum ImportStep: String, Codable, Hashable, Sendable, CaseIterable {
        case from = "from"
        case link = "link"
        case pick = "pick"
        case run = "run"
        case done = "done"
    }
    enum Kind: String, Codable, Hashable, Sendable, CaseIterable {
        case song = "song"
        case album = "album"
        case artist = "artist"
        case playlist = "playlist"
    }
    enum MiniBack: String, Codable, Hashable, Sendable, CaseIterable {
        case themed = "themed"
        case blurred = "blurred"
        case gradient = "gradient"
        case black = "black"
    }
    enum MiniKind: String, Codable, Hashable, Sendable, CaseIterable {
        case expressive = "expressive"
        case modern = "modern"
        case vintage = "vintage"
    }
    enum Page: String, Codable, Hashable, Sendable, CaseIterable {
        case home = "home"
        case search = "search"
        case library = "library"
        case dj = "dj"
        case collection = "collection"
        case queue = "queue"
        case equalizer = "equalizer"
        case podcasts = "podcasts"
        case stats = "stats"
        case together = "together"
        case downloads = "downloads"
        case history = "history"
        case imports = "imports"
    }
    enum SettingKind: String, Codable, Hashable, Sendable, CaseIterable {
        case toggle = "toggle"
        case choice = "choice"
        case slider = "slider"
        case link = "link"
        case action = "action"
        case field = "field"
        case info = "info"
        case colors = "colors"
        case widget = "widget"
    }
    enum Transition: String, Codable, Hashable, Sendable, CaseIterable {
        case none = "none"
        case crossfade = "crossfade"
        case dj = "dj"
    }
    struct About: Codable, Hashable, Sendable {
        var liked: Bool = false
        var downloaded: Bool = false
        var pinned: Bool = false
        var saved: Bool = false
        var canSave: Bool = false
        var own: Bool = false
        var convertible: Bool = false
        var updatable: Bool = false
        var inside: Bool = false
        var hasArtist: Bool = false
        var hasAlbum: Bool = false
        var canCover: Bool = false
        var covered: Bool = false
        var episode: Bool = false
        var later: Bool = false
        var played: Bool = false
        var hasPodcast: Bool = false
        var versioned: Bool = false
        enum CodingKeys: String, CodingKey {
            case liked = "liked"
            case downloaded = "downloaded"
            case pinned = "pinned"
            case saved = "saved"
            case canSave = "can-save"
            case own = "own"
            case convertible = "convertible"
            case updatable = "updatable"
            case inside = "inside"
            case hasArtist = "has-artist"
            case hasAlbum = "has-album"
            case canCover = "can-cover"
            case covered = "covered"
            case episode = "episode"
            case later = "later"
            case played = "played"
            case hasPodcast = "has-podcast"
            case versioned = "versioned"
        }
    }
    struct Asking: Codable, Hashable, Sendable {
        var id: String = ""
        var name: String = ""
        var code: String = ""
        var waiting: Bool = false
        enum CodingKeys: String, CodingKey {
            case id = "id"
            case name = "name"
            case code = "code"
            case waiting = "waiting"
        }
    }
    struct BackupCopy: Codable, Hashable, Sendable {
        var title: String = ""
        var note: String = ""
        var safety: Bool = false
        enum CodingKeys: String, CodingKey {
            case title = "title"
            case note = "note"
            case safety = "safety"
        }
    }
    struct Band: Codable, Hashable, Sendable {
        var at: Double = 0.0
        var gain: Double = 0.0
        var label: String = ""
        enum CodingKeys: String, CodingKey {
            case at = "at"
            case gain = "gain"
            case label = "label"
        }
    }
    struct Bench: Codable, Hashable, Sendable {
        var people: [Song] = []
        enum CodingKeys: String, CodingKey {
            case people = "people"
        }
    }
    struct Channel: Codable, Hashable, Sendable {
        var name: String = ""
        var note: String = ""
        var photo: Picture = Picture()
        var chosen: Bool = false
        enum CodingKeys: String, CodingKey {
            case name = "name"
            case note = "note"
            case photo = "photo"
            case chosen = "chosen"
        }
    }
    struct Choice: Codable, Hashable, Sendable {
        var id: String = ""
        var name: String = ""
        var note: String = ""
        var has: Bool = false
        enum CodingKeys: String, CodingKey {
            case id = "id"
            case name = "name"
            case note = "note"
            case has = "has"
        }
    }
    struct Day: Codable, Hashable, Sendable {
        var title: String = ""
        var rows: [Played] = []
        enum CodingKeys: String, CodingKey {
            case title = "title"
            case rows = "rows"
        }
    }
    struct DeckInfo: Codable, Hashable, Sendable {
        var tempo: String = ""
        var key: String = ""
        var wave: [Double] = []
        var mark: Double = 0.0
        var chip: UInt32 = 0
        var clock: String = ""
        var sections: [SectionInfo] = []
        enum CodingKeys: String, CodingKey {
            case tempo = "tempo"
            case key = "key"
            case wave = "wave"
            case mark = "mark"
            case chip = "chip"
            case clock = "clock"
            case sections = "sections"
        }
    }
    struct Device: Codable, Hashable, Sendable {
        var id: String = ""
        var name: String = ""
        var note: String = ""
        var kind: Int = 0
        var active: Bool = false
        var busy: Bool = false
        var paired: Bool = false
        enum CodingKeys: String, CodingKey {
            case id = "id"
            case name = "name"
            case note = "note"
            case kind = "kind"
            case active = "active"
            case busy = "busy"
            case paired = "paired"
        }
    }
    struct Episode: Codable, Hashable, Sendable {
        var song: Song = Song()
        var about: String = ""
        var brief: String = ""
        var stats: String = ""
        var part: Double = 0.0
        var played: Bool = false
        enum CodingKeys: String, CodingKey {
            case song = "song"
            case about = "about"
            case brief = "brief"
            case stats = "stats"
            case part = "part"
            case played = "played"
        }
    }
    struct Fact: Codable, Hashable, Sendable {
        var name: String = ""
        var value: String = ""
        enum CodingKeys: String, CodingKey {
            case name = "name"
            case value = "value"
        }
    }
    struct HomeShelf: Codable, Hashable, Sendable {
        var key: String = ""
        var title: String = ""
        var label: String = ""
        var thumb: Song = Song()
        var pictured: Bool = false
        var style: Int = 0
        var rows: Int = 0
        var action: Int = 0
        var items: [Item] = []
        enum CodingKeys: String, CodingKey {
            case key = "key"
            case title = "title"
            case label = "label"
            case thumb = "thumb"
            case pictured = "pictured"
            case style = "style"
            case rows = "rows"
            case action = "action"
            case items = "items"
        }
    }
    struct ImportRow: Codable, Hashable, Sendable {
        var song: Song = Song()
        var picked: Bool = false
        var state: Int = 0
        var progress: Double = 0.0
        enum CodingKeys: String, CodingKey {
            case song = "song"
            case picked = "picked"
            case state = "state"
            case progress = "progress"
        }
    }
    struct Item: Codable, Hashable, Sendable {
        var kind: Kind = Kind.song
        var song: Song = Song()
        enum CodingKeys: String, CodingKey {
            case kind = "kind"
            case song = "song"
        }
    }
    struct Keys: Codable, Hashable, Sendable {
        var group: String = ""
        var name: String = ""
        var text: String = ""
        enum CodingKeys: String, CodingKey {
            case group = "group"
            case name = "name"
            case text = "text"
        }
    }
    struct Loading: Codable, Hashable, Sendable {
        var song: Song = Song()
        var progress: Double = 0.0
        var failed: String = ""
        enum CodingKeys: String, CodingKey {
            case song = "song"
            case progress = "progress"
            case failed = "failed"
        }
    }
    struct MenuEntry: Codable, Hashable, Sendable {
        var icon: Int = 0
        var text: String = ""
        var note: String = ""
        var act: Action = Action.play
        enum CodingKeys: String, CodingKey {
            case icon = "icon"
            case text = "text"
            case note = "note"
            case act = "act"
        }
    }
    struct MenuGroup: Codable, Hashable, Sendable {
        var rows: [MenuEntry] = []
        var pair: Bool = false
        enum CodingKeys: String, CodingKey {
            case rows = "rows"
            case pair = "pair"
        }
    }
    struct Named: Codable, Hashable, Sendable {
        var id: String = ""
        var name: String = ""
        enum CodingKeys: String, CodingKey {
            case id = "id"
            case name = "name"
        }
    }
    struct NewsLine: Codable, Hashable, Sendable {
        var kind: Int = 0
        var text: String = ""
        enum CodingKeys: String, CodingKey {
            case kind = "kind"
            case text = "text"
        }
    }
    struct Pairing: Codable, Hashable, Sendable {
        var kind: String = ""
        var name: String = ""
        var text: String = ""
        var digits: Int = 0
        var printed: Bool = false
        var rejected: Bool = false
        enum CodingKeys: String, CodingKey {
            case kind = "kind"
            case name = "name"
            case text = "text"
            case digits = "digits"
            case printed = "printed"
            case rejected = "rejected"
        }
    }
    struct Palette: Codable, Hashable, Sendable {
        var primary: UInt32 = 0
        var onPrimary: UInt32 = 0
        var primaryContainer: UInt32 = 0
        var onPrimaryContainer: UInt32 = 0
        var secondaryContainer: UInt32 = 0
        var onSecondaryContainer: UInt32 = 0
        var tertiary: UInt32 = 0
        var tertiaryContainer: UInt32 = 0
        var onTertiaryContainer: UInt32 = 0
        var surface: UInt32 = 0
        var containerLow: UInt32 = 0
        var container: UInt32 = 0
        var containerHigh: UInt32 = 0
        var containerHighest: UInt32 = 0
        var onSurface: UInt32 = 0
        var onSurfaceVariant: UInt32 = 0
        var outlineVariant: UInt32 = 0
        var primaryFixed: UInt32 = 0
        enum CodingKeys: String, CodingKey {
            case primary = "primary"
            case onPrimary = "on-primary"
            case primaryContainer = "primary-container"
            case onPrimaryContainer = "on-primary-container"
            case secondaryContainer = "secondary-container"
            case onSecondaryContainer = "on-secondary-container"
            case tertiary = "tertiary"
            case tertiaryContainer = "tertiary-container"
            case onTertiaryContainer = "on-tertiary-container"
            case surface = "surface"
            case containerLow = "container-low"
            case container = "container"
            case containerHigh = "container-high"
            case containerHighest = "container-highest"
            case onSurface = "on-surface"
            case onSurfaceVariant = "on-surface-variant"
            case outlineVariant = "outline-variant"
            case primaryFixed = "primary-fixed"
        }
    }
    struct Person: Codable, Hashable, Sendable {
        var id: String = ""
        var name: String = ""
        var letter: String = ""
        var host: Bool = false
        var me: Bool = false
        var online: Bool = false
        enum CodingKeys: String, CodingKey {
            case id = "id"
            case name = "name"
            case letter = "letter"
            case host = "host"
            case me = "me"
            case online = "online"
        }
    }
    struct Pin: Codable, Hashable, Sendable {
        var x: Double = 0.0
        var y: Double = 0.0
        enum CodingKeys: String, CodingKey {
            case x = "x"
            case y = "y"
        }
    }
    struct Played: Codable, Hashable, Sendable {
        var key: String = ""
        var song: Song = Song()
        var when: String = ""
        enum CodingKeys: String, CodingKey {
            case key = "key"
            case song = "song"
            case when = "when"
        }
    }
    struct PodcastShelf: Codable, Hashable, Sendable {
        var title: String = ""
        var opens: Bool = false
        var songs: Bool = false
        var items: [Item] = []
        enum CodingKeys: String, CodingKey {
            case title = "title"
            case opens = "opens"
            case songs = "songs"
            case items = "items"
        }
    }
    struct PosterFamily: Codable, Hashable, Sendable {
        var name: String = ""
        var kinds: [PosterKind] = []
        enum CodingKeys: String, CodingKey {
            case name = "name"
            case kinds = "kinds"
        }
    }
    struct PosterKind: Codable, Hashable, Sendable {
        var index: Int = 0
        var name: String = ""
        var picture: Picture = Picture()
        var ready: Bool = false
        var back: Bool = false
        var align: Bool = false
        var cover: Bool = false
        var words: Bool = false
        var sized: Bool = false
        enum CodingKeys: String, CodingKey {
            case index = "index"
            case name = "name"
            case picture = "picture"
            case ready = "ready"
            case back = "back"
            case align = "align"
            case cover = "cover"
            case words = "words"
            case sized = "sized"
        }
    }
    struct PosterStyle: Codable, Hashable, Sendable {
        var format: Int = 0
        var layout: Int = 0
        var back: Int = 0
        var mood: Int = 0
        var seed: String = ""
        var backColor: String = ""
        var ink: String = ""
        var second: String = ""
        var font: Int = 0
        var align: Int = 0
        var text: Double = 0.0
        var size: Double = 0.0
        var cover: Bool = false
        var title: Bool = false
        var artist: Bool = false
        var words: Bool = false
        var code: Bool = false
        var bar: Bool = false
        var logo: Bool = false
        var icon: Bool = false
        var iconName: Int = 0
        var place: Int = 0
        var mark: Double = 0.0
        var film: Int = 0
        var filmBack: Int = 0
        var effect: Int = 0
        var seconds: Double = 0.0
        var strength: Double = 0.0
        var sharp: Bool = false
        enum CodingKeys: String, CodingKey {
            case format = "format"
            case layout = "layout"
            case back = "back"
            case mood = "mood"
            case seed = "seed"
            case backColor = "back-color"
            case ink = "ink"
            case second = "second"
            case font = "font"
            case align = "align"
            case text = "text"
            case size = "size"
            case cover = "cover"
            case title = "title"
            case artist = "artist"
            case words = "words"
            case code = "code"
            case bar = "bar"
            case logo = "logo"
            case icon = "icon"
            case iconName = "icon-name"
            case place = "place"
            case mark = "mark"
            case film = "film"
            case filmBack = "film-back"
            case effect = "effect"
            case seconds = "seconds"
            case strength = "strength"
            case sharp = "sharp"
        }
    }
    struct Ranked: Codable, Hashable, Sendable {
        var song: Song = Song()
        var note: String = ""
        var part: Double = 0.0
        enum CodingKeys: String, CodingKey {
            case song = "song"
            case note = "note"
            case part = "part"
        }
    }
    struct Row: Codable, Hashable, Sendable {
        var title: String = ""
        var items: [Item] = []
        enum CodingKeys: String, CodingKey {
            case title = "title"
            case items = "items"
        }
    }
    struct SectionInfo: Codable, Hashable, Sendable {
        var from: Double = 0.0
        var to: Double = 0.0
        var kind: Int = 0
        enum CodingKeys: String, CodingKey {
            case from = "from"
            case to = "to"
            case kind = "kind"
        }
    }
    struct Setting: Codable, Hashable, Sendable {
        var id: String = ""
        var kind: SettingKind = SettingKind.toggle
        var title: String = ""
        var note: String = ""
        var icon: Int = 0
        var enabled: Bool = false
        var on: Bool = false
        var movable: Bool = false
        var value: Double = 0.0
        var initial: Double = 0.0
        var from: Double = 0.0
        var to: Double = 0.0
        var step: Double = 0.0
        var shown: String = ""
        var options: [String] = []
        var chosen: Int = 0
        var confirm: String = ""
        enum CodingKeys: String, CodingKey {
            case id = "id"
            case kind = "kind"
            case title = "title"
            case note = "note"
            case icon = "icon"
            case enabled = "enabled"
            case on = "on"
            case movable = "movable"
            case value = "value"
            case initial = "initial"
            case from = "from"
            case to = "to"
            case step = "step"
            case shown = "shown"
            case options = "options"
            case chosen = "chosen"
            case confirm = "confirm"
        }
    }
    struct SettingGroup: Codable, Hashable, Sendable {
        var title: String = ""
        var note: String = ""
        var rows: [Setting] = []
        enum CodingKeys: String, CodingKey {
            case title = "title"
            case note = "note"
            case rows = "rows"
        }
    }
    struct SetupStep: Codable, Hashable, Sendable {
        var kind: String = ""
        var title: String = ""
        var text: String = ""
        var hue: Double = 0.0
        var rows: [Setting] = []
        enum CodingKeys: String, CodingKey {
            case kind = "kind"
            case title = "title"
            case text = "text"
            case hue = "hue"
            case rows = "rows"
        }
    }
    struct Song: Codable, Hashable, Sendable {
        var title: String = ""
        var artist: String = ""
        var tint: UInt32 = 0
        var shade: UInt32 = 0
        var id: String = ""
        var art: String = ""
        var length: String = ""
        var spotify: Bool = false
        var gone: Bool = false
        enum CodingKeys: String, CodingKey {
            case title = "title"
            case artist = "artist"
            case tint = "tint"
            case shade = "shade"
            case id = "id"
            case art = "art"
            case length = "length"
            case spotify = "spotify"
            case gone = "gone"
        }
    }
    struct Spot: Codable, Hashable, Sendable {
        var id: String = ""
        var text: String = ""
        enum CodingKeys: String, CodingKey {
            case id = "id"
            case text = "text"
        }
    }
    struct SpotGroup: Codable, Hashable, Sendable {
        var title: String = ""
        var rows: [Spot] = []
        enum CodingKeys: String, CodingKey {
            case title = "title"
            case rows = "rows"
        }
    }
    struct StoryLine: Codable, Hashable, Sendable {
        var text: String = ""
        var x: Double = 0.0
        var y: Double = 0.0
        var w: Double = 0.0
        var size: Double = 0.0
        var weight: Int = 0
        var ink: UInt32 = 0
        var align: Int = 0
        var scale: Double = 0.0
        enum CodingKeys: String, CodingKey {
            case text = "text"
            case x = "x"
            case y = "y"
            case w = "w"
            case size = "size"
            case weight = "weight"
            case ink = "ink"
            case align = "align"
            case scale = "scale"
        }
    }
    struct Swatch: Codable, Hashable, Sendable {
        var ink: UInt32 = 0
        var code: String = ""
        enum CodingKeys: String, CodingKey {
            case ink = "ink"
            case code = "code"
        }
    }
    struct Syllable: Codable, Hashable, Sendable {
        var text: String = ""
        var start: Int = 0
        var end: Int = 0
        var letters: [String] = []
        var first: Int = 0
        var roman: String = ""
        enum CodingKeys: String, CodingKey {
            case text = "text"
            case start = "start"
            case end = "end"
            case letters = "letters"
            case first = "first"
            case roman = "roman"
        }
    }
    struct TourStep: Codable, Hashable, Sendable {
        var title: String = ""
        var text: String = ""
        enum CodingKeys: String, CodingKey {
            case title = "title"
            case text = "text"
        }
    }
    struct Verse: Codable, Hashable, Sendable {
        var text: String = ""
        var start: Int = 0
        var end: Int = 0
        var words: [Word] = []
        var syllabled: Bool = false
        var translation: String = ""
        var romanized: String = ""
        var echo: String = ""
        var echoWords: [Word] = []
        var echoFirst: Bool = false
        var side: Int = 0
        var rtl: Bool = false
        var gap: Bool = false
        enum CodingKeys: String, CodingKey {
            case text = "text"
            case start = "start"
            case end = "end"
            case words = "words"
            case syllabled = "syllabled"
            case translation = "translation"
            case romanized = "romanized"
            case echo = "echo"
            case echoWords = "echo-words"
            case echoFirst = "echo-first"
            case side = "side"
            case rtl = "rtl"
            case gap = "gap"
        }
    }
    struct Wish: Codable, Hashable, Sendable {
        var id: String = ""
        var from: String = ""
        var song: Song = Song()
        enum CodingKeys: String, CodingKey {
            case id = "id"
            case from = "from"
            case song = "song"
        }
    }
    struct Word: Codable, Hashable, Sendable {
        var parts: [Syllable] = []
        var start: Int = 0
        var end: Int = 0
        var count: Int = 0
        var space: Bool = false
        var held: Bool = false
        enum CodingKeys: String, CodingKey {
            case parts = "parts"
            case start = "start"
            case end = "end"
            case count = "count"
            case space = "space"
            case held = "held"
        }
    }
    @Observable @MainActor final class Accounts {
        fileprivate var spotify_: String = ""
        var spotify: String { get { spotify_ } set { spotify_ = newValue; Bridge.set("Accounts.spotify", newValue) } }
        fileprivate var google_: String = ""
        var google: String { get { google_ } set { google_ = newValue; Bridge.set("Accounts.google", newValue) } }
        fileprivate var photo_: Picture = Picture()
        var photo: Picture { get { photo_ } set { photo_ = newValue; Bridge.set("Accounts.photo", newValue) } }
        fileprivate var lastfm_: String = ""
        var lastfm: String { get { lastfm_ } set { lastfm_ = newValue; Bridge.set("Accounts.lastfm", newValue) } }
        fileprivate var listenbrainz_: String = ""
        var listenbrainz: String { get { listenbrainz_ } set { listenbrainz_ = newValue; Bridge.set("Accounts.listenbrainz", newValue) } }
        fileprivate var sonosphere_: String = ""
        var sonosphere: String { get { sonosphere_ } set { sonosphere_ = newValue; Bridge.set("Accounts.sonosphere", newValue) } }
        fileprivate var teal_: String = ""
        var teal: String { get { teal_ } set { teal_ = newValue; Bridge.set("Accounts.teal", newValue) } }
        fileprivate var netease_: String = ""
        var netease: String { get { netease_ } set { netease_ = newValue; Bridge.set("Accounts.netease", newValue) } }
        fileprivate var qqmusic_: String = ""
        var qqmusic: String { get { qqmusic_ } set { qqmusic_ = newValue; Bridge.set("Accounts.qqmusic", newValue) } }
        fileprivate var spotifyNote_: String = ""
        var spotifyNote: String { get { spotifyNote_ } set { spotifyNote_ = newValue; Bridge.set("Accounts.spotify-note", newValue) } }
        fileprivate var spotifyOff_: Bool = false
        var spotifyOff: Bool { get { spotifyOff_ } set { spotifyOff_ = newValue; Bridge.set("Accounts.spotify-off", newValue) } }
        fileprivate var googleNote_: String = ""
        var googleNote: String { get { googleNote_ } set { googleNote_ = newValue; Bridge.set("Accounts.google-note", newValue) } }
        fileprivate var photoCut_: Picture = Picture()
        var photoCut: Picture { get { photoCut_ } set { photoCut_ = newValue; Bridge.set("Accounts.photo-cut", newValue) } }
        fileprivate var handle_: String = ""
        var handle: String { get { handle_ } set { handle_ = newValue; Bridge.set("Accounts.handle", newValue) } }
        fileprivate var busy_: Bool = false
        var busy: Bool { get { busy_ } set { busy_ = newValue; Bridge.set("Accounts.busy", newValue) } }
        fileprivate var error_: String = ""
        var error: String { get { error_ } set { error_ = newValue; Bridge.set("Accounts.error", newValue) } }
        fileprivate var window_: Bool = false
        var window: Bool { get { window_ } set { window_ = newValue; Bridge.set("Accounts.window", newValue) } }
        fileprivate var token_: String = ""
        var token: String { get { token_ } set { token_ = newValue; Bridge.set("Accounts.token", newValue) } }
        fileprivate var channels_: [Channel] = []
        var channels: [Channel] { get { channels_ } set { channels_ = newValue; Bridge.set("Accounts.channels", newValue) } }
        func openWindow(_ v0: Dialog) { Bridge.call("Accounts.open-window", [v0]) }
        func paste(_ v0: Dialog, _ v1: String) { Bridge.call("Accounts.paste", [v0, v1]) }
        func showToken() { Bridge.call("Accounts.show-token", []) }
        func saveToken(_ v0: String) { Bridge.call("Accounts.save-token", [v0]) }
        func copyToken() { Bridge.call("Accounts.copy-token", []) }
        func showChannels() { Bridge.call("Accounts.show-channels", []) }
        func chooseChannel(_ v0: Int) { Bridge.call("Accounts.choose-channel", [v0]) }
        func loginLastfm(_ v0: String, _ v1: String) { Bridge.call("Accounts.login-lastfm", [v0, v1]) }
        func loginListenbrainz(_ v0: String, _ v1: String) { Bridge.call("Accounts.login-listenbrainz", [v0, v1]) }
        func loginTeal(_ v0: String, _ v1: String) { Bridge.call("Accounts.login-teal", [v0, v1]) }
        func logout(_ v0: Dialog) { Bridge.call("Accounts.logout", [v0]) }
        func visit(_ v0: String) { Bridge.call("Accounts.visit", [v0]) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "spotify": guard let v: String = Bridge.read(json) else { return nil }; return { accounts.spotify_ = v }
            case "google": guard let v: String = Bridge.read(json) else { return nil }; return { accounts.google_ = v }
            case "photo": guard let v: Picture = Bridge.read(json) else { return nil }; return { accounts.photo_ = v }
            case "lastfm": guard let v: String = Bridge.read(json) else { return nil }; return { accounts.lastfm_ = v }
            case "listenbrainz": guard let v: String = Bridge.read(json) else { return nil }; return { accounts.listenbrainz_ = v }
            case "sonosphere": guard let v: String = Bridge.read(json) else { return nil }; return { accounts.sonosphere_ = v }
            case "teal": guard let v: String = Bridge.read(json) else { return nil }; return { accounts.teal_ = v }
            case "netease": guard let v: String = Bridge.read(json) else { return nil }; return { accounts.netease_ = v }
            case "qqmusic": guard let v: String = Bridge.read(json) else { return nil }; return { accounts.qqmusic_ = v }
            case "spotify-note": guard let v: String = Bridge.read(json) else { return nil }; return { accounts.spotifyNote_ = v }
            case "spotify-off": guard let v: Bool = Bridge.read(json) else { return nil }; return { accounts.spotifyOff_ = v }
            case "google-note": guard let v: String = Bridge.read(json) else { return nil }; return { accounts.googleNote_ = v }
            case "photo-cut": guard let v: Picture = Bridge.read(json) else { return nil }; return { accounts.photoCut_ = v }
            case "handle": guard let v: String = Bridge.read(json) else { return nil }; return { accounts.handle_ = v }
            case "busy": guard let v: Bool = Bridge.read(json) else { return nil }; return { accounts.busy_ = v }
            case "error": guard let v: String = Bridge.read(json) else { return nil }; return { accounts.error_ = v }
            case "window": guard let v: Bool = Bridge.read(json) else { return nil }; return { accounts.window_ = v }
            case "token": guard let v: String = Bridge.read(json) else { return nil }; return { accounts.token_ = v }
            case "channels": guard let v: [Channel] = Bridge.read(json) else { return nil }; return { accounts.channels_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Catalog {
        fileprivate var typing_: Bool = false
        var typing: Bool { get { typing_ } set { typing_ = newValue; Bridge.set("Catalog.typing", newValue) } }
        fileprivate var seek_: Bool = false
        var seek: Bool { get { seek_ } set { seek_ = newValue; Bridge.set("Catalog.seek", newValue) } }
        fileprivate var shelves_: [HomeShelf] = []
        var shelves: [HomeShelf] { get { shelves_ } set { shelves_ = newValue; Bridge.set("Catalog.shelves", newValue) } }
        fileprivate var moreHome_: Bool = false
        var moreHome: Bool { get { moreHome_ } set { moreHome_ = newValue; Bridge.set("Catalog.more-home", newValue) } }
        fileprivate var portrait_: Picture = Picture()
        var portrait: Picture { get { portrait_ } set { portrait_ = newValue; Bridge.set("Catalog.portrait", newValue) } }
        fileprivate var portraitVeil_: Picture = Picture()
        var portraitVeil: Picture { get { portraitVeil_ } set { portraitVeil_ = newValue; Bridge.set("Catalog.portrait-veil", newValue) } }
        fileprivate var portraitHaze_: Picture = Picture()
        var portraitHaze: Picture { get { portraitHaze_ } set { portraitHaze_ = newValue; Bridge.set("Catalog.portrait-haze", newValue) } }
        fileprivate var portraitDrawn_: Bool = false
        var portraitDrawn: Bool { get { portraitDrawn_ } set { portraitDrawn_ = newValue; Bridge.set("Catalog.portrait-drawn", newValue) } }
        fileprivate var film_: Picture = Picture()
        var film: Picture { get { film_ } set { film_ = newValue; Bridge.set("Catalog.film", newValue) } }
        fileprivate var genres_: [Item] = []
        var genres: [Item] { get { genres_ } set { genres_ = newValue; Bridge.set("Catalog.genres", newValue) } }
        fileprivate var results_: [Item] = []
        var results: [Item] { get { results_ } set { results_ = newValue; Bridge.set("Catalog.results", newValue) } }
        fileprivate var searching_: Bool = false
        var searching: Bool { get { searching_ } set { searching_ = newValue; Bridge.set("Catalog.searching", newValue) } }
        fileprivate var resultsTitle_: String = ""
        var resultsTitle: String { get { resultsTitle_ } set { resultsTitle_ = newValue; Bridge.set("Catalog.results-title", newValue) } }
        fileprivate var resultsNote_: String = ""
        var resultsNote: String { get { resultsNote_ } set { resultsNote_ = newValue; Bridge.set("Catalog.results-note", newValue) } }
        fileprivate var linkProblem_: String = ""
        var linkProblem: String { get { linkProblem_ } set { linkProblem_ = newValue; Bridge.set("Catalog.link-problem", newValue) } }
        fileprivate var problem_: String = ""
        var problem: String { get { problem_ } set { problem_ = newValue; Bridge.set("Catalog.problem", newValue) } }
        fileprivate var kind_: Int = 0
        var kind: Int { get { kind_ } set { kind_ = newValue; Bridge.set("Catalog.kind", newValue) } }
        fileprivate var kinds_: [String] = []
        var kinds: [String] { get { kinds_ } set { kinds_ = newValue; Bridge.set("Catalog.kinds", newValue) } }
        fileprivate var podcasts_: [Item] = []
        var podcasts: [Item] { get { podcasts_ } set { podcasts_ = newValue; Bridge.set("Catalog.podcasts", newValue) } }
        fileprivate var searchingPodcasts_: Bool = false
        var searchingPodcasts: Bool { get { searchingPodcasts_ } set { searchingPodcasts_ = newValue; Bridge.set("Catalog.searching-podcasts", newValue) } }
        fileprivate var suggestions_: [String] = []
        var suggestions: [String] { get { suggestions_ } set { suggestions_ = newValue; Bridge.set("Catalog.suggestions", newValue) } }
        fileprivate var seeking_: Bool = false
        var seeking: Bool { get { seeking_ } set { seeking_ = newValue; Bridge.set("Catalog.seeking", newValue) } }
        fileprivate var genresOpen_: Bool = false
        var genresOpen: Bool { get { genresOpen_ } set { genresOpen_ = newValue; Bridge.set("Catalog.genres-open", newValue) } }
        fileprivate var hearing_: Int = 0
        var hearing: Int { get { hearing_ } set { hearing_ = newValue; Bridge.set("Catalog.hearing", newValue) } }
        fileprivate var loudness_: Double = 0.0
        var loudness: Double { get { loudness_ } set { loudness_ = newValue; Bridge.set("Catalog.loudness", newValue) } }
        fileprivate var typed_: String = ""
        var typed: String { get { typed_ } set { typed_ = newValue; Bridge.set("Catalog.typed", newValue) } }
        fileprivate var hearComputer_: Bool = false
        var hearComputer: Bool { get { hearComputer_ } set { hearComputer_ = newValue; Bridge.set("Catalog.hear-computer", newValue) } }
        fileprivate var songs_: [Song] = []
        var songs: [Song] { get { songs_ } set { songs_ = newValue; Bridge.set("Catalog.songs", newValue) } }
        fileprivate var related_: [Row] = []
        var related: [Row] { get { related_ } set { related_ = newValue; Bridge.set("Catalog.related", newValue) } }
        fileprivate var biography_: String = ""
        var biography: String { get { biography_ } set { biography_ = newValue; Bridge.set("Catalog.biography", newValue) } }
        fileprivate var loading_: Bool = false
        var loading: Bool { get { loading_ } set { loading_ = newValue; Bridge.set("Catalog.loading", newValue) } }
        fileprivate var error_: String = ""
        var error: String { get { error_ } set { error_ = newValue; Bridge.set("Catalog.error", newValue) } }
        fileprivate var hasMore_: Bool = false
        var hasMore: Bool { get { hasMore_ } set { hasMore_ = newValue; Bridge.set("Catalog.has-more", newValue) } }
        fileprivate var canSave_: Bool = false
        var canSave: Bool { get { canSave_ } set { canSave_ = newValue; Bridge.set("Catalog.can-save", newValue) } }
        fileprivate var saved_: Bool = false
        var saved: Bool { get { saved_ } set { saved_ = newValue; Bridge.set("Catalog.saved", newValue) } }
        fileprivate var cheers_: Int = 0
        var cheers: Int { get { cheers_ } set { cheers_ = newValue; Bridge.set("Catalog.cheers", newValue) } }
        fileprivate var query_: String = ""
        var query: String { get { query_ } set { query_ = newValue; Bridge.set("Catalog.query", newValue) } }
        fileprivate var sort_: Int = 0
        var sort: Int { get { sort_ } set { sort_ = newValue; Bridge.set("Catalog.sort", newValue) } }
        fileprivate var reverse_: Bool = false
        var reverse: Bool { get { reverse_ } set { reverse_ = newValue; Bridge.set("Catalog.reverse", newValue) } }
        fileprivate var picking_: Bool = false
        var picking: Bool { get { picking_ } set { picking_ = newValue; Bridge.set("Catalog.picking", newValue) } }
        fileprivate var picked_: Int = 0
        var picked: Int { get { picked_ } set { picked_ = newValue; Bridge.set("Catalog.picked", newValue) } }
        fileprivate var picksMade_: Int = 0
        var picksMade: Int { get { picksMade_ } set { picksMade_ = newValue; Bridge.set("Catalog.picks-made", newValue) } }
        fileprivate var own_: Bool = false
        var own: Bool { get { own_ } set { own_ = newValue; Bridge.set("Catalog.own", newValue) } }
        func loadMoreHome() { Bridge.call("Catalog.load-more-home", []) }
        func shelfNear(_ v0: Int, _ v1: Bool) { Bridge.call("Catalog.shelf-near", [v0, v1]) }
        func homeRested() { Bridge.call("Catalog.home-rested", []) }
        func shelfAction(_ v0: String) { Bridge.call("Catalog.shelf-action", [v0]) }
        func surprise() { Bridge.call("Catalog.surprise", []) }
        func playResults(_ v0: Int) { Bridge.call("Catalog.play-results", [v0]) }
        func search(_ v0: String) { Bridge.call("Catalog.search", [v0]) }
        func searchPodcasts(_ v0: String) { Bridge.call("Catalog.search-podcasts", [v0]) }
        func recognize() { Bridge.call("Catalog.recognize", []) }
        func retry() { Bridge.call("Catalog.retry", []) }
        func open(_ v0: Item) { Bridge.call("Catalog.open", [v0]) }
        func play(_ v0: Int) { Bridge.call("Catalog.play", [v0]) }
        func more() { Bridge.call("Catalog.more", []) }
        func save() { Bridge.call("Catalog.save", []) }
        func arrange() { Bridge.call("Catalog.arrange", []) }
        func isPicked(_ v0: String, _ v1: Int) async -> Bool { await Bridge.ask("Catalog.is-picked", [v0, v1], or: false) }
        func pick(_ v0: String) { Bridge.call("Catalog.pick", [v0]) }
        func pickAll() { Bridge.call("Catalog.pick-all", []) }
        func pickNone() { Bridge.call("Catalog.pick-none", []) }
        func actPicked(_ v0: Action) { Bridge.call("Catalog.act-picked", [v0]) }
        func pickedToPlaylist() { Bridge.call("Catalog.picked-to-playlist", []) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "typing": guard let v: Bool = Bridge.read(json) else { return nil }; return { catalog.typing_ = v }
            case "seek": guard let v: Bool = Bridge.read(json) else { return nil }; return { catalog.seek_ = v }
            case "shelves": guard let v: [HomeShelf] = Bridge.read(json) else { return nil }; return { catalog.shelves_ = v }
            case "more-home": guard let v: Bool = Bridge.read(json) else { return nil }; return { catalog.moreHome_ = v }
            case "portrait": guard let v: Picture = Bridge.read(json) else { return nil }; return { catalog.portrait_ = v }
            case "portrait-veil": guard let v: Picture = Bridge.read(json) else { return nil }; return { catalog.portraitVeil_ = v }
            case "portrait-haze": guard let v: Picture = Bridge.read(json) else { return nil }; return { catalog.portraitHaze_ = v }
            case "portrait-drawn": guard let v: Bool = Bridge.read(json) else { return nil }; return { catalog.portraitDrawn_ = v }
            case "film": guard let v: Picture = Bridge.read(json) else { return nil }; return { catalog.film_ = v }
            case "genres": guard let v: [Item] = Bridge.read(json) else { return nil }; return { catalog.genres_ = v }
            case "results": guard let v: [Item] = Bridge.read(json) else { return nil }; return { catalog.results_ = v }
            case "searching": guard let v: Bool = Bridge.read(json) else { return nil }; return { catalog.searching_ = v }
            case "results-title": guard let v: String = Bridge.read(json) else { return nil }; return { catalog.resultsTitle_ = v }
            case "results-note": guard let v: String = Bridge.read(json) else { return nil }; return { catalog.resultsNote_ = v }
            case "link-problem": guard let v: String = Bridge.read(json) else { return nil }; return { catalog.linkProblem_ = v }
            case "problem": guard let v: String = Bridge.read(json) else { return nil }; return { catalog.problem_ = v }
            case "kind": guard let v: Int = Bridge.read(json) else { return nil }; return { catalog.kind_ = v }
            case "kinds": guard let v: [String] = Bridge.read(json) else { return nil }; return { catalog.kinds_ = v }
            case "podcasts": guard let v: [Item] = Bridge.read(json) else { return nil }; return { catalog.podcasts_ = v }
            case "searching-podcasts": guard let v: Bool = Bridge.read(json) else { return nil }; return { catalog.searchingPodcasts_ = v }
            case "suggestions": guard let v: [String] = Bridge.read(json) else { return nil }; return { catalog.suggestions_ = v }
            case "seeking": guard let v: Bool = Bridge.read(json) else { return nil }; return { catalog.seeking_ = v }
            case "genres-open": guard let v: Bool = Bridge.read(json) else { return nil }; return { catalog.genresOpen_ = v }
            case "hearing": guard let v: Int = Bridge.read(json) else { return nil }; return { catalog.hearing_ = v }
            case "loudness": guard let v: Double = Bridge.read(json) else { return nil }; return { catalog.loudness_ = v }
            case "typed": guard let v: String = Bridge.read(json) else { return nil }; return { catalog.typed_ = v }
            case "hear-computer": guard let v: Bool = Bridge.read(json) else { return nil }; return { catalog.hearComputer_ = v }
            case "songs": guard let v: [Song] = Bridge.read(json) else { return nil }; return { catalog.songs_ = v }
            case "related": guard let v: [Row] = Bridge.read(json) else { return nil }; return { catalog.related_ = v }
            case "biography": guard let v: String = Bridge.read(json) else { return nil }; return { catalog.biography_ = v }
            case "loading": guard let v: Bool = Bridge.read(json) else { return nil }; return { catalog.loading_ = v }
            case "error": guard let v: String = Bridge.read(json) else { return nil }; return { catalog.error_ = v }
            case "has-more": guard let v: Bool = Bridge.read(json) else { return nil }; return { catalog.hasMore_ = v }
            case "can-save": guard let v: Bool = Bridge.read(json) else { return nil }; return { catalog.canSave_ = v }
            case "saved": guard let v: Bool = Bridge.read(json) else { return nil }; return { catalog.saved_ = v }
            case "cheers": guard let v: Int = Bridge.read(json) else { return nil }; return { catalog.cheers_ = v }
            case "query": guard let v: String = Bridge.read(json) else { return nil }; return { catalog.query_ = v }
            case "sort": guard let v: Int = Bridge.read(json) else { return nil }; return { catalog.sort_ = v }
            case "reverse": guard let v: Bool = Bridge.read(json) else { return nil }; return { catalog.reverse_ = v }
            case "picking": guard let v: Bool = Bridge.read(json) else { return nil }; return { catalog.picking_ = v }
            case "picked": guard let v: Int = Bridge.read(json) else { return nil }; return { catalog.picked_ = v }
            case "picks-made": guard let v: Int = Bridge.read(json) else { return nil }; return { catalog.picksMade_ = v }
            case "own": guard let v: Bool = Bridge.read(json) else { return nil }; return { catalog.own_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Cinema {
        fileprivate var open_: Bool = false
        var open: Bool { get { open_ } set { open_ = newValue; Bridge.set("Cinema.open", newValue) } }
        fileprivate var aside_: Aside = Aside.none
        var aside: Aside { get { aside_ } set { aside_ = newValue; Bridge.set("Cinema.aside", newValue) } }
        fileprivate var subtitles_: Bool = false
        var subtitles: Bool { get { subtitles_ } set { subtitles_ = newValue; Bridge.set("Cinema.subtitles", newValue) } }
        fileprivate var controls_: Bool = false
        var controls: Bool { get { controls_ } set { controls_ = newValue; Bridge.set("Cinema.controls", newValue) } }
        fileprivate var stirs_: Int = 0
        var stirs: Int { get { stirs_ } set { stirs_ = newValue; Bridge.set("Cinema.stirs", newValue) } }
        func turn(_ v0: Bool) { Bridge.call("Cinema.turn", [v0]) }
        func stirred() { Bridge.call("Cinema.stirred", []) }
        func start() { Bridge.call("Cinema.start", []) }
        func leave() { Bridge.call("Cinema.leave", []) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "open": guard let v: Bool = Bridge.read(json) else { return nil }; return { cinema.open_ = v }
            case "aside": guard let v: Aside = Bridge.read(json) else { return nil }; return { cinema.aside_ = v }
            case "subtitles": guard let v: Bool = Bridge.read(json) else { return nil }; return { cinema.subtitles_ = v }
            case "controls": guard let v: Bool = Bridge.read(json) else { return nil }; return { cinema.controls_ = v }
            case "stirs": guard let v: Int = Bridge.read(json) else { return nil }; return { cinema.stirs_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Devices {
        fileprivate var enabled_: Bool = false
        var enabled: Bool { get { enabled_ } set { enabled_ = newValue; Bridge.set("Devices.enabled", newValue) } }
        fileprivate var elsewhere_: String = ""
        var elsewhere: String { get { elsewhere_ } set { elsewhere_ = newValue; Bridge.set("Devices.elsewhere", newValue) } }
        fileprivate var near_: [Device] = []
        var near: [Device] { get { near_ } set { near_ = newValue; Bridge.set("Devices.near", newValue) } }
        fileprivate var casts_: [Device] = []
        var casts: [Device] { get { casts_ } set { casts_ = newValue; Bridge.set("Devices.casts", newValue) } }
        fileprivate var asking_: [Asking] = []
        var asking: [Asking] { get { asking_ } set { asking_ = newValue; Bridge.set("Devices.asking", newValue) } }
        fileprivate var pairing_: Pairing = Pairing()
        var pairing: Pairing { get { pairing_ } set { pairing_ = newValue; Bridge.set("Devices.pairing", newValue) } }
        fileprivate var address_: String = ""
        var address: String { get { address_ } set { address_ = newValue; Bridge.set("Devices.address", newValue) } }
        fileprivate var problem_: String = ""
        var problem: String { get { problem_ } set { problem_ = newValue; Bridge.set("Devices.problem", newValue) } }
        func watch() { Bridge.call("Devices.watch", []) }
        func setEnabled(_ v0: Bool) { Bridge.call("Devices.set-enabled", [v0]) }
        func here() { Bridge.call("Devices.here", []) }
        func choose(_ v0: String) { Bridge.call("Devices.choose", [v0]) }
        func cast(_ v0: String) { Bridge.call("Devices.cast", [v0]) }
        func forget(_ v0: String) { Bridge.call("Devices.forget", [v0]) }
        func answer(_ v0: String, _ v1: Bool) { Bridge.call("Devices.answer", [v0, v1]) }
        func connectTo(_ v0: String) { Bridge.call("Devices.connect-to", [v0]) }
        func sendCode(_ v0: String) { Bridge.call("Devices.send-code", [v0]) }
        func copyCode() { Bridge.call("Devices.copy-code", []) }
        func stopPairing() { Bridge.call("Devices.stop-pairing", []) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "enabled": guard let v: Bool = Bridge.read(json) else { return nil }; return { devices.enabled_ = v }
            case "elsewhere": guard let v: String = Bridge.read(json) else { return nil }; return { devices.elsewhere_ = v }
            case "near": guard let v: [Device] = Bridge.read(json) else { return nil }; return { devices.near_ = v }
            case "casts": guard let v: [Device] = Bridge.read(json) else { return nil }; return { devices.casts_ = v }
            case "asking": guard let v: [Asking] = Bridge.read(json) else { return nil }; return { devices.asking_ = v }
            case "pairing": guard let v: Pairing = Bridge.read(json) else { return nil }; return { devices.pairing_ = v }
            case "address": guard let v: String = Bridge.read(json) else { return nil }; return { devices.address_ = v }
            case "problem": guard let v: String = Bridge.read(json) else { return nil }; return { devices.problem_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Fresh {
        fileprivate var busy_: Bool = false
        var busy: Bool { get { busy_ } set { busy_ = newValue; Bridge.set("Fresh.busy", newValue) } }
        func again() { Bridge.call("Fresh.again", []) }
        func start() { Bridge.call("Fresh.start", []) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "busy": guard let v: Bool = Bridge.read(json) else { return nil }; return { fresh.busy_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Help {
        fileprivate var keys_: [Keys] = []
        var keys: [Keys] { get { keys_ } set { keys_ = newValue; Bridge.set("Help.keys", newValue) } }
        fileprivate var report_: String = ""
        var report: String { get { report_ } set { report_ = newValue; Bridge.set("Help.report", newValue) } }
        func copyReport() { Bridge.call("Help.copy-report", []) }
        func clearReports() { Bridge.call("Help.clear-reports", []) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "keys": guard let v: [Keys] = Bridge.read(json) else { return nil }; return { help.keys_ = v }
            case "report": guard let v: String = Bridge.read(json) else { return nil }; return { help.report_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Imports {
        fileprivate var step_: ImportStep = ImportStep.from
        var step: ImportStep { get { step_ } set { step_ = newValue; Bridge.set("Imports.step", newValue) } }
        fileprivate var busy_: Bool = false
        var busy: Bool { get { busy_ } set { busy_ = newValue; Bridge.set("Imports.busy", newValue) } }
        fileprivate var stopping_: Bool = false
        var stopping: Bool { get { stopping_ } set { stopping_ = newValue; Bridge.set("Imports.stopping", newValue) } }
        fileprivate var error_: String = ""
        var error: String { get { error_ } set { error_ = newValue; Bridge.set("Imports.error", newValue) } }
        fileprivate var doing_: String = ""
        var doing: String { get { doing_ } set { doing_ = newValue; Bridge.set("Imports.doing", newValue) } }
        fileprivate var progress_: Double = 0.0
        var progress: Double { get { progress_ } set { progress_ = newValue; Bridge.set("Imports.progress", newValue) } }
        fileprivate var linked_: Bool = false
        var linked: Bool { get { linked_ } set { linked_ = newValue; Bridge.set("Imports.linked", newValue) } }
        fileprivate var links_: String = ""
        var links: String { get { links_ } set { links_ = newValue; Bridge.set("Imports.links", newValue) } }
        fileprivate var name_: String = ""
        var name: String { get { name_ } set { name_ = newValue; Bridge.set("Imports.name", newValue) } }
        fileprivate var intoLikes_: Bool = false
        var intoLikes: Bool { get { intoLikes_ } set { intoLikes_ = newValue; Bridge.set("Imports.into-likes", newValue) } }
        fileprivate var youtube_: Bool = false
        var youtube: Bool { get { youtube_ } set { youtube_ = newValue; Bridge.set("Imports.youtube", newValue) } }
        fileprivate var tab_: Int = 0
        var tab: Int { get { tab_ } set { tab_ = newValue; Bridge.set("Imports.tab", newValue) } }
        fileprivate var rows_: [ImportRow] = []
        var rows: [ImportRow] { get { rows_ } set { rows_ = newValue; Bridge.set("Imports.rows", newValue) } }
        fileprivate var picked_: Int = 0
        var picked: Int { get { picked_ } set { picked_ = newValue; Bridge.set("Imports.picked", newValue) } }
        fileprivate var allPicked_: Bool = false
        var allPicked: Bool { get { allPicked_ } set { allPicked_ = newValue; Bridge.set("Imports.all-picked", newValue) } }
        fileprivate var last_: String = ""
        var last: String { get { last_ } set { last_ = newValue; Bridge.set("Imports.last", newValue) } }
        fileprivate var lastNote_: String = ""
        var lastNote: String { get { lastNote_ } set { lastNote_ = newValue; Bridge.set("Imports.last-note", newValue) } }
        fileprivate var found_: String = ""
        var found: String { get { found_ } set { found_ = newValue; Bridge.set("Imports.found", newValue) } }
        fileprivate var total_: String = ""
        var total: String { get { total_ } set { total_ = newValue; Bridge.set("Imports.total", newValue) } }
        fileprivate var failed_: [Song] = []
        var failed: [Song] { get { failed_ } set { failed_ = newValue; Bridge.set("Imports.failed", newValue) } }
        fileprivate var doubtful_: [Song] = []
        var doubtful: [Song] { get { doubtful_ } set { doubtful_ = newValue; Bridge.set("Imports.doubtful", newValue) } }
        fileprivate var missing_: [Song] = []
        var missing: [Song] { get { missing_ } set { missing_ = newValue; Bridge.set("Imports.missing", newValue) } }
        fileprivate var more_: String = ""
        var more: String { get { more_ } set { more_ = newValue; Bridge.set("Imports.more", newValue) } }
        fileprivate var choosing_: String = ""
        var choosing: String { get { choosing_ } set { choosing_ = newValue; Bridge.set("Imports.choosing", newValue) } }
        fileprivate var wanted_: String = ""
        var wanted: String { get { wanted_ } set { wanted_ = newValue; Bridge.set("Imports.wanted", newValue) } }
        fileprivate var weighing_: Bool = false
        var weighing: Bool { get { weighing_ } set { weighing_ = newValue; Bridge.set("Imports.weighing", newValue) } }
        fileprivate var choices_: [ImportRow] = []
        var choices: [ImportRow] { get { choices_ } set { choices_ = newValue; Bridge.set("Imports.choices", newValue) } }
        fileprivate var words_: String = ""
        var words: String { get { words_ } set { words_ = newValue; Bridge.set("Imports.words", newValue) } }
        func open() { Bridge.call("Imports.open", []) }
        func back() { Bridge.call("Imports.back", []) }
        func spotify() { Bridge.call("Imports.spotify", []) }
        func showTab(_ v0: Int) { Bridge.call("Imports.show-tab", [v0]) }
        func toggle(_ v0: Int) { Bridge.call("Imports.toggle", [v0]) }
        func toggleAll() { Bridge.call("Imports.toggle-all", []) }
        func read(_ v0: String) { Bridge.call("Imports.read", [v0]) }
        func openFile() { Bridge.call("Imports.open-file", []) }
        func openApp() { Bridge.call("Imports.open-app", []) }
        func start() { Bridge.call("Imports.start", []) }
        func cancel() { Bridge.call("Imports.cancel", []) }
        func review() { Bridge.call("Imports.review", []) }
        func finish() { Bridge.call("Imports.finish", []) }
        func check(_ v0: Int) { Bridge.call("Imports.check", [v0]) }
        func find(_ v0: Int) { Bridge.call("Imports.find", [v0]) }
        func look(_ v0: String) { Bridge.call("Imports.look", [v0]) }
        func choose(_ v0: Int) { Bridge.call("Imports.choose", [v0]) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "step": guard let v: ImportStep = Bridge.read(json) else { return nil }; return { imports.step_ = v }
            case "busy": guard let v: Bool = Bridge.read(json) else { return nil }; return { imports.busy_ = v }
            case "stopping": guard let v: Bool = Bridge.read(json) else { return nil }; return { imports.stopping_ = v }
            case "error": guard let v: String = Bridge.read(json) else { return nil }; return { imports.error_ = v }
            case "doing": guard let v: String = Bridge.read(json) else { return nil }; return { imports.doing_ = v }
            case "progress": guard let v: Double = Bridge.read(json) else { return nil }; return { imports.progress_ = v }
            case "linked": guard let v: Bool = Bridge.read(json) else { return nil }; return { imports.linked_ = v }
            case "links": guard let v: String = Bridge.read(json) else { return nil }; return { imports.links_ = v }
            case "name": guard let v: String = Bridge.read(json) else { return nil }; return { imports.name_ = v }
            case "into-likes": guard let v: Bool = Bridge.read(json) else { return nil }; return { imports.intoLikes_ = v }
            case "youtube": guard let v: Bool = Bridge.read(json) else { return nil }; return { imports.youtube_ = v }
            case "tab": guard let v: Int = Bridge.read(json) else { return nil }; return { imports.tab_ = v }
            case "rows": guard let v: [ImportRow] = Bridge.read(json) else { return nil }; return { imports.rows_ = v }
            case "picked": guard let v: Int = Bridge.read(json) else { return nil }; return { imports.picked_ = v }
            case "all-picked": guard let v: Bool = Bridge.read(json) else { return nil }; return { imports.allPicked_ = v }
            case "last": guard let v: String = Bridge.read(json) else { return nil }; return { imports.last_ = v }
            case "last-note": guard let v: String = Bridge.read(json) else { return nil }; return { imports.lastNote_ = v }
            case "found": guard let v: String = Bridge.read(json) else { return nil }; return { imports.found_ = v }
            case "total": guard let v: String = Bridge.read(json) else { return nil }; return { imports.total_ = v }
            case "failed": guard let v: [Song] = Bridge.read(json) else { return nil }; return { imports.failed_ = v }
            case "doubtful": guard let v: [Song] = Bridge.read(json) else { return nil }; return { imports.doubtful_ = v }
            case "missing": guard let v: [Song] = Bridge.read(json) else { return nil }; return { imports.missing_ = v }
            case "more": guard let v: String = Bridge.read(json) else { return nil }; return { imports.more_ = v }
            case "choosing": guard let v: String = Bridge.read(json) else { return nil }; return { imports.choosing_ = v }
            case "wanted": guard let v: String = Bridge.read(json) else { return nil }; return { imports.wanted_ = v }
            case "weighing": guard let v: Bool = Bridge.read(json) else { return nil }; return { imports.weighing_ = v }
            case "choices": guard let v: [ImportRow] = Bridge.read(json) else { return nil }; return { imports.choices_ = v }
            case "words": guard let v: String = Bridge.read(json) else { return nil }; return { imports.words_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Library {
        fileprivate var filter_: Int = 0
        var filter: Int { get { filter_ } set { filter_ = newValue; Bridge.set("Library.filter", newValue) } }
        fileprivate var fromSongs_: Bool = false
        var fromSongs: Bool { get { fromSongs_ } set { fromSongs_ = newValue; Bridge.set("Library.from-songs", newValue) } }
        fileprivate var sorts_: [String] = []
        var sorts: [String] { get { sorts_ } set { sorts_ = newValue; Bridge.set("Library.sorts", newValue) } }
        fileprivate var sort_: Int = 0
        var sort: Int { get { sort_ } set { sort_ = newValue; Bridge.set("Library.sort", newValue) } }
        fileprivate var ascending_: Bool = false
        var ascending: Bool { get { ascending_ } set { ascending_ = newValue; Bridge.set("Library.ascending", newValue) } }
        fileprivate var manual_: Bool = false
        var manual: Bool { get { manual_ } set { manual_ = newValue; Bridge.set("Library.manual", newValue) } }
        fileprivate var grid_: Bool = false
        var grid: Bool { get { grid_ } set { grid_ = newValue; Bridge.set("Library.grid", newValue) } }
        fileprivate var query_: String = ""
        var query: String { get { query_ } set { query_ = newValue; Bridge.set("Library.query", newValue) } }
        fileprivate var loading_: Bool = false
        var loading: Bool { get { loading_ } set { loading_ = newValue; Bridge.set("Library.loading", newValue) } }
        fileprivate var spotify_: Bool = false
        var spotify: Bool { get { spotify_ } set { spotify_ = newValue; Bridge.set("Library.spotify", newValue) } }
        fileprivate var items_: [Item] = []
        var items: [Item] { get { items_ } set { items_ = newValue; Bridge.set("Library.items", newValue) } }
        fileprivate var fixed_: Int = 0
        var fixed: Int { get { fixed_ } set { fixed_ = newValue; Bridge.set("Library.fixed", newValue) } }
        fileprivate var songs_: [Song] = []
        var songs: [Song] { get { songs_ } set { songs_ = newValue; Bridge.set("Library.songs", newValue) } }
        func changed() { Bridge.call("Library.changed", []) }
        func sortBy(_ v0: Int) { Bridge.call("Library.sort-by", [v0]) }
        func flip() { Bridge.call("Library.flip", []) }
        func move(_ v0: Int, _ v1: Int) { Bridge.call("Library.move", [v0, v1]) }
        func play(_ v0: Int) { Bridge.call("Library.play", [v0]) }
        func create(_ v0: String) { Bridge.call("Library.create", [v0]) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "filter": guard let v: Int = Bridge.read(json) else { return nil }; return { library.filter_ = v }
            case "from-songs": guard let v: Bool = Bridge.read(json) else { return nil }; return { library.fromSongs_ = v }
            case "sorts": guard let v: [String] = Bridge.read(json) else { return nil }; return { library.sorts_ = v }
            case "sort": guard let v: Int = Bridge.read(json) else { return nil }; return { library.sort_ = v }
            case "ascending": guard let v: Bool = Bridge.read(json) else { return nil }; return { library.ascending_ = v }
            case "manual": guard let v: Bool = Bridge.read(json) else { return nil }; return { library.manual_ = v }
            case "grid": guard let v: Bool = Bridge.read(json) else { return nil }; return { library.grid_ = v }
            case "query": guard let v: String = Bridge.read(json) else { return nil }; return { library.query_ = v }
            case "loading": guard let v: Bool = Bridge.read(json) else { return nil }; return { library.loading_ = v }
            case "spotify": guard let v: Bool = Bridge.read(json) else { return nil }; return { library.spotify_ = v }
            case "items": guard let v: [Item] = Bridge.read(json) else { return nil }; return { library.items_ = v }
            case "fixed": guard let v: Int = Bridge.read(json) else { return nil }; return { library.fixed_ = v }
            case "songs": guard let v: [Song] = Bridge.read(json) else { return nil }; return { library.songs_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Lists {
        fileprivate var playlists_: [Choice] = []
        var playlists: [Choice] { get { playlists_ } set { playlists_ = newValue; Bridge.set("Lists.playlists", newValue) } }
        fileprivate var online_: Bool = false
        var online: Bool { get { online_ } set { online_ = newValue; Bridge.set("Lists.online", newValue) } }
        fileprivate var facts_: [Fact] = []
        var facts: [Fact] { get { facts_ } set { facts_ = newValue; Bridge.set("Lists.facts", newValue) } }
        fileprivate var loading_: [Loading] = []
        var loading: [Loading] { get { loading_ } set { loading_ = newValue; Bridge.set("Lists.loading", newValue) } }
        fileprivate var ready_: [Song] = []
        var ready: [Song] { get { ready_ } set { ready_ = newValue; Bridge.set("Lists.ready", newValue) } }
        fileprivate var space_: String = ""
        var space: String { get { space_ } set { space_ = newValue; Bridge.set("Lists.space", newValue) } }
        fileprivate var paused_: Bool = false
        var paused: Bool { get { paused_ } set { paused_ = newValue; Bridge.set("Lists.paused", newValue) } }
        fileprivate var openedKept_: Bool = false
        var openedKept: Bool { get { openedKept_ } set { openedKept_ = newValue; Bridge.set("Lists.opened-kept", newValue) } }
        fileprivate var openedProgress_: Double = 0.0
        var openedProgress: Double { get { openedProgress_ } set { openedProgress_ = newValue; Bridge.set("Lists.opened-progress", newValue) } }
        func addTo(_ v0: String) { Bridge.call("Lists.add-to", [v0]) }
        func create(_ v0: String) { Bridge.call("Lists.create", [v0]) }
        func rename(_ v0: String) { Bridge.call("Lists.rename", [v0]) }
        func play(_ v0: Int) { Bridge.call("Lists.play", [v0]) }
        func cancel(_ v0: String) { Bridge.call("Lists.cancel", [v0]) }
        func retry() { Bridge.call("Lists.retry", []) }
        func pause() { Bridge.call("Lists.pause", []) }
        func saveOpened() { Bridge.call("Lists.save-opened", []) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "playlists": guard let v: [Choice] = Bridge.read(json) else { return nil }; return { lists.playlists_ = v }
            case "online": guard let v: Bool = Bridge.read(json) else { return nil }; return { lists.online_ = v }
            case "facts": guard let v: [Fact] = Bridge.read(json) else { return nil }; return { lists.facts_ = v }
            case "loading": guard let v: [Loading] = Bridge.read(json) else { return nil }; return { lists.loading_ = v }
            case "ready": guard let v: [Song] = Bridge.read(json) else { return nil }; return { lists.ready_ = v }
            case "space": guard let v: String = Bridge.read(json) else { return nil }; return { lists.space_ = v }
            case "paused": guard let v: Bool = Bridge.read(json) else { return nil }; return { lists.paused_ = v }
            case "opened-kept": guard let v: Bool = Bridge.read(json) else { return nil }; return { lists.openedKept_ = v }
            case "opened-progress": guard let v: Double = Bridge.read(json) else { return nil }; return { lists.openedProgress_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Look {
        fileprivate var minimal_: Bool = false
        var minimal: Bool { get { minimal_ } set { minimal_ = newValue; Bridge.set("Look.minimal", newValue) } }
        fileprivate var compact_: Bool = false
        var compact: Bool { get { compact_ } set { compact_ = newValue; Bridge.set("Look.compact", newValue) } }
        fileprivate var square_: Bool = false
        var square: Bool { get { square_ } set { square_ = newValue; Bridge.set("Look.square", newValue) } }
        fileprivate(set) var rail: Double = 0.0
        fileprivate(set) var head: Double = 0.0
        fileprivate(set) var nudge: Double = 0.0
        fileprivate(set) var paneGap: Double = 0.0
        fileprivate(set) var paneCorner: Double = 0.0
        fileprivate var flush_: Bool = false
        var flush: Bool { get { flush_ } set { flush_ = newValue; Bridge.set("Look.flush", newValue) } }
        fileprivate(set) var aside: Double = 0.0
        fileprivate var dense_: Double = 0.0
        var dense: Double { get { dense_ } set { dense_ = newValue; Bridge.set("Look.dense", newValue) } }
        fileprivate var phone_: Bool = false
        var phone: Bool { get { phone_ } set { phone_ = newValue; Bridge.set("Look.phone", newValue) } }
        fileprivate var badge_: Picture = Picture()
        var badge: Picture { get { badge_ } set { badge_ = newValue; Bridge.set("Look.badge", newValue) } }
        fileprivate(set) var here: String = ""
        fileprivate var asleep_: Bool = false
        var asleep: Bool { get { asleep_ } set { asleep_ = newValue; Bridge.set("Look.asleep", newValue) } }
        fileprivate var top_: Double = 0.0
        var top: Double { get { top_ } set { top_ = newValue; Bridge.set("Look.top", newValue) } }
        fileprivate var bottom_: Double = 0.0
        var bottom: Double { get { bottom_ } set { bottom_ = newValue; Bridge.set("Look.bottom", newValue) } }
        fileprivate var left_: Double = 0.0
        var left: Double { get { left_ } set { left_ = newValue; Bridge.set("Look.left", newValue) } }
        fileprivate var right_: Double = 0.0
        var right: Double { get { right_ } set { right_ = newValue; Bridge.set("Look.right", newValue) } }
        fileprivate var keys_: Double = 0.0
        var keys: Double { get { keys_ } set { keys_ = newValue; Bridge.set("Look.keys", newValue) } }
        fileprivate var over_: Double = 0.0
        var over: Double { get { over_ } set { over_ = newValue; Bridge.set("Look.over", newValue) } }
        fileprivate var under_: Double = 0.0
        var under: Double { get { under_ } set { under_ = newValue; Bridge.set("Look.under", newValue) } }
        fileprivate var cover_: CoverStyle = CoverStyle.rounded
        var cover: CoverStyle { get { cover_ } set { cover_ = newValue; Bridge.set("Look.cover", newValue) } }
        fileprivate var canvasOnly_: Bool = false
        var canvasOnly: Bool { get { canvasOnly_ } set { canvasOnly_ = newValue; Bridge.set("Look.canvas-only", newValue) } }
        fileprivate var wavy_: Bool = false
        var wavy: Bool { get { wavy_ } set { wavy_ = newValue; Bridge.set("Look.wavy", newValue) } }
        fileprivate var backdrop_: Int = 0
        var backdrop: Int { get { backdrop_ } set { backdrop_ = newValue; Bridge.set("Look.backdrop", newValue) } }
        fileprivate var hasSystem_: Bool = false
        var hasSystem: Bool { get { hasSystem_ } set { hasSystem_ = newValue; Bridge.set("Look.has-system", newValue) } }
        fileprivate var rounder_: Bool = false
        var rounder: Bool { get { rounder_ } set { rounder_ = newValue; Bridge.set("Look.rounder", newValue) } }
        fileprivate var font_: String = ""
        var font: String { get { font_ } set { font_ = newValue; Bridge.set("Look.font", newValue) } }
        fileprivate var longTitles_: Bool = false
        var longTitles: Bool { get { longTitles_ } set { longTitles_ = newValue; Bridge.set("Look.long-titles", newValue) } }
        fileprivate var columns_: Int = 0
        var columns: Int { get { columns_ } set { columns_ = newValue; Bridge.set("Look.columns", newValue) } }
        fileprivate var bottomBar_: Bool = false
        var bottomBar: Bool { get { bottomBar_ } set { bottomBar_ = newValue; Bridge.set("Look.bottom-bar", newValue) } }
        fileprivate var castButton_: Bool = false
        var castButton: Bool { get { castButton_ } set { castButton_ = newValue; Bridge.set("Look.cast-button", newValue) } }
        fileprivate var squarePlay_: Bool = false
        var squarePlay: Bool { get { squarePlay_ } set { squarePlay_ = newValue; Bridge.set("Look.square-play", newValue) } }
        fileprivate var coverZoom_: Bool = false
        var coverZoom: Bool { get { coverZoom_ } set { coverZoom_ = newValue; Bridge.set("Look.cover-zoom", newValue) } }
        fileprivate var coverLive_: Bool = false
        var coverLive: Bool { get { coverLive_ } set { coverLive_ = newValue; Bridge.set("Look.cover-live", newValue) } }
        fileprivate var mono_: Bool = false
        var mono: Bool { get { mono_ } set { mono_ = newValue; Bridge.set("Look.mono", newValue) } }
        fileprivate var crop_: Bool = false
        var crop: Bool { get { crop_ } set { crop_ = newValue; Bridge.set("Look.crop", newValue) } }
        fileprivate var swapped_: Bool = false
        var swapped: Bool { get { swapped_ } set { swapped_ = newValue; Bridge.set("Look.swapped", newValue) } }
        fileprivate var thickness_: Double = 0.0
        var thickness: Double { get { thickness_ } set { thickness_ = newValue; Bridge.set("Look.thickness", newValue) } }
        fileprivate var lineShown_: Bool = false
        var lineShown: Bool { get { lineShown_ } set { lineShown_ = newValue; Bridge.set("Look.line-shown", newValue) } }
        fileprivate var lineAbove_: Bool = false
        var lineAbove: Bool { get { lineAbove_ } set { lineAbove_ = newValue; Bridge.set("Look.line-above", newValue) } }
        fileprivate var hideControls_: Bool = false
        var hideControls: Bool { get { hideControls_ } set { hideControls_ = newValue; Bridge.set("Look.hide-controls", newValue) } }
        fileprivate var lyricsLabel_: Bool = false
        var lyricsLabel: Bool { get { lyricsLabel_ } set { lyricsLabel_ = newValue; Bridge.set("Look.lyrics-label", newValue) } }
        fileprivate var riseFade_: Bool = false
        var riseFade: Bool { get { riseFade_ } set { riseFade_ = newValue; Bridge.set("Look.rise-fade", newValue) } }
        func rescaled() { Bridge.call("Look.rescaled", []) }
        func systemChanged(_ v0: Bool) { Bridge.call("Look.system-changed", [v0]) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "minimal": guard let v: Bool = Bridge.read(json) else { return nil }; return { look.minimal_ = v }
            case "compact": guard let v: Bool = Bridge.read(json) else { return nil }; return { look.compact_ = v }
            case "square": guard let v: Bool = Bridge.read(json) else { return nil }; return { look.square_ = v }
            case "rail": guard let v: Double = Bridge.read(json) else { return nil }; return { look.rail = v }
            case "head": guard let v: Double = Bridge.read(json) else { return nil }; return { look.head = v }
            case "nudge": guard let v: Double = Bridge.read(json) else { return nil }; return { look.nudge = v }
            case "pane-gap": guard let v: Double = Bridge.read(json) else { return nil }; return { look.paneGap = v }
            case "pane-corner": guard let v: Double = Bridge.read(json) else { return nil }; return { look.paneCorner = v }
            case "flush": guard let v: Bool = Bridge.read(json) else { return nil }; return { look.flush_ = v }
            case "aside": guard let v: Double = Bridge.read(json) else { return nil }; return { look.aside = v }
            case "dense": guard let v: Double = Bridge.read(json) else { return nil }; return { look.dense_ = v }
            case "phone": guard let v: Bool = Bridge.read(json) else { return nil }; return { look.phone_ = v }
            case "badge": guard let v: Picture = Bridge.read(json) else { return nil }; return { look.badge_ = v }
            case "here": guard let v: String = Bridge.read(json) else { return nil }; return { look.here = v }
            case "asleep": guard let v: Bool = Bridge.read(json) else { return nil }; return { look.asleep_ = v }
            case "top": guard let v: Double = Bridge.read(json) else { return nil }; return { look.top_ = v }
            case "bottom": guard let v: Double = Bridge.read(json) else { return nil }; return { look.bottom_ = v }
            case "left": guard let v: Double = Bridge.read(json) else { return nil }; return { look.left_ = v }
            case "right": guard let v: Double = Bridge.read(json) else { return nil }; return { look.right_ = v }
            case "keys": guard let v: Double = Bridge.read(json) else { return nil }; return { look.keys_ = v }
            case "over": guard let v: Double = Bridge.read(json) else { return nil }; return { look.over_ = v }
            case "under": guard let v: Double = Bridge.read(json) else { return nil }; return { look.under_ = v }
            case "cover": guard let v: CoverStyle = Bridge.read(json) else { return nil }; return { look.cover_ = v }
            case "canvas-only": guard let v: Bool = Bridge.read(json) else { return nil }; return { look.canvasOnly_ = v }
            case "wavy": guard let v: Bool = Bridge.read(json) else { return nil }; return { look.wavy_ = v }
            case "backdrop": guard let v: Int = Bridge.read(json) else { return nil }; return { look.backdrop_ = v }
            case "has-system": guard let v: Bool = Bridge.read(json) else { return nil }; return { look.hasSystem_ = v }
            case "rounder": guard let v: Bool = Bridge.read(json) else { return nil }; return { look.rounder_ = v }
            case "font": guard let v: String = Bridge.read(json) else { return nil }; return { look.font_ = v }
            case "long-titles": guard let v: Bool = Bridge.read(json) else { return nil }; return { look.longTitles_ = v }
            case "columns": guard let v: Int = Bridge.read(json) else { return nil }; return { look.columns_ = v }
            case "bottom-bar": guard let v: Bool = Bridge.read(json) else { return nil }; return { look.bottomBar_ = v }
            case "cast-button": guard let v: Bool = Bridge.read(json) else { return nil }; return { look.castButton_ = v }
            case "square-play": guard let v: Bool = Bridge.read(json) else { return nil }; return { look.squarePlay_ = v }
            case "cover-zoom": guard let v: Bool = Bridge.read(json) else { return nil }; return { look.coverZoom_ = v }
            case "cover-live": guard let v: Bool = Bridge.read(json) else { return nil }; return { look.coverLive_ = v }
            case "mono": guard let v: Bool = Bridge.read(json) else { return nil }; return { look.mono_ = v }
            case "crop": guard let v: Bool = Bridge.read(json) else { return nil }; return { look.crop_ = v }
            case "swapped": guard let v: Bool = Bridge.read(json) else { return nil }; return { look.swapped_ = v }
            case "thickness": guard let v: Double = Bridge.read(json) else { return nil }; return { look.thickness_ = v }
            case "line-shown": guard let v: Bool = Bridge.read(json) else { return nil }; return { look.lineShown_ = v }
            case "line-above": guard let v: Bool = Bridge.read(json) else { return nil }; return { look.lineAbove_ = v }
            case "hide-controls": guard let v: Bool = Bridge.read(json) else { return nil }; return { look.hideControls_ = v }
            case "lyrics-label": guard let v: Bool = Bridge.read(json) else { return nil }; return { look.lyricsLabel_ = v }
            case "rise-fade": guard let v: Bool = Bridge.read(json) else { return nil }; return { look.riseFade_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Lyrics {
        fileprivate var from_: Int = 0
        var from: Int { get { from_ } set { from_ = newValue; Bridge.set("Lyrics.from", newValue) } }
        fileprivate var verses_: [Verse] = []
        var verses: [Verse] { get { verses_ } set { verses_ = newValue; Bridge.set("Lyrics.verses", newValue) } }
        fileprivate var synced_: Bool = false
        var synced: Bool { get { synced_ } set { synced_ = newValue; Bridge.set("Lyrics.synced", newValue) } }
        fileprivate var lit_: [Bool] = []
        var lit: [Bool] { get { lit_ } set { lit_ = newValue; Bridge.set("Lyrics.lit", newValue) } }
        fileprivate var line_: Int = 0
        var line: Int { get { line_ } set { line_ = newValue; Bridge.set("Lyrics.line", newValue) } }
        fileprivate var lastLit_: Int = 0
        var lastLit: Int { get { lastLit_ } set { lastLit_ = newValue; Bridge.set("Lyrics.last-lit", newValue) } }
        fileprivate var now_: Int = 0
        var now: Int { get { now_ } set { now_ = newValue; Bridge.set("Lyrics.now", newValue) } }
        fileprivate var watched_: Bool = false
        var watched: Bool { get { watched_ } set { watched_ = newValue; Bridge.set("Lyrics.watched", newValue) } }
        fileprivate var source_: String = ""
        var source: String { get { source_ } set { source_ = newValue; Bridge.set("Lyrics.source", newValue) } }
        fileprivate var writers_: String = ""
        var writers: String { get { writers_ } set { writers_ = newValue; Bridge.set("Lyrics.writers", newValue) } }
        fileprivate var note_: String = ""
        var note: String { get { note_ } set { note_ = newValue; Bridge.set("Lyrics.note", newValue) } }
        fileprivate var searching_: Bool = false
        var searching: Bool { get { searching_ } set { searching_ = newValue; Bridge.set("Lyrics.searching", newValue) } }
        fileprivate var offset_: Int = 0
        var offset: Int { get { offset_ } set { offset_ = newValue; Bridge.set("Lyrics.offset", newValue) } }
        fileprivate var effect_: Int = 0
        var effect: Int { get { effect_ } set { effect_ = newValue; Bridge.set("Lyrics.effect", newValue) } }
        fileprivate var size_: Double = 0.0
        var size: Double { get { size_ } set { size_ = newValue; Bridge.set("Lyrics.size", newValue) } }
        fileprivate var spacing_: Double = 0.0
        var spacing: Double { get { spacing_ } set { spacing_ = newValue; Bridge.set("Lyrics.spacing", newValue) } }
        fileprivate var align_: Int = 0
        var align: Int { get { align_ } set { align_ = newValue; Bridge.set("Lyrics.align", newValue) } }
        fileprivate var neutral_: Bool = false
        var neutral: Bool { get { neutral_ } set { neutral_ = newValue; Bridge.set("Lyrics.neutral", newValue) } }
        fileprivate var brighter_: Bool = false
        var brighter: Bool { get { brighter_ } set { brighter_ = newValue; Bridge.set("Lyrics.brighter", newValue) } }
        fileprivate var echoAlways_: Bool = false
        var echoAlways: Bool { get { echoAlways_ } set { echoAlways_ = newValue; Bridge.set("Lyrics.echo-always", newValue) } }
        fileprivate var tapToSeek_: Bool = false
        var tapToSeek: Bool { get { tapToSeek_ } set { tapToSeek_ = newValue; Bridge.set("Lyrics.tap-to-seek", newValue) } }
        fileprivate var blur_: Bool = false
        var blur: Bool { get { blur_ } set { blur_ = newValue; Bridge.set("Lyrics.blur", newValue) } }
        fileprivate var autoScroll_: Bool = false
        var autoScroll: Bool { get { autoScroll_ } set { autoScroll_ = newValue; Bridge.set("Lyrics.auto-scroll", newValue) } }
        fileprivate var singerSides_: Bool = false
        var singerSides: Bool { get { singerSides_ } set { singerSides_ = newValue; Bridge.set("Lyrics.singer-sides", newValue) } }
        fileprivate var syllables_: Bool = false
        var syllables: Bool { get { syllables_ } set { syllables_ = newValue; Bridge.set("Lyrics.syllables", newValue) } }
        fileprivate var translate_: Bool = false
        var translate: Bool { get { translate_ } set { translate_ = newValue; Bridge.set("Lyrics.translate", newValue) } }
        fileprivate var romanize_: Bool = false
        var romanize: Bool { get { romanize_ } set { romanize_ = newValue; Bridge.set("Lyrics.romanize", newValue) } }
        fileprivate var translating_: Bool = false
        var translating: Bool { get { translating_ } set { translating_ = newValue; Bridge.set("Lyrics.translating", newValue) } }
        fileprivate(set) var ink: UInt32 = 0
        fileprivate(set) var dim: Double = 0.0
        func seek(_ v0: Int) { Bridge.call("Lyrics.seek", [v0]) }
        func shift(_ v0: Int) { Bridge.call("Lyrics.shift", [v0]) }
        func refresh() { Bridge.call("Lyrics.refresh", []) }
        func styleChanged() { Bridge.call("Lyrics.style-changed", []) }
        func helpChanged() { Bridge.call("Lyrics.help-changed", []) }
        func copy() { Bridge.call("Lyrics.copy", []) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "from": guard let v: Int = Bridge.read(json) else { return nil }; return { lyrics.from_ = v }
            case "verses": guard let v: [Verse] = Bridge.read(json) else { return nil }; return { lyrics.verses_ = v }
            case "synced": guard let v: Bool = Bridge.read(json) else { return nil }; return { lyrics.synced_ = v }
            case "lit": guard let v: [Bool] = Bridge.read(json) else { return nil }; return { lyrics.lit_ = v }
            case "line": guard let v: Int = Bridge.read(json) else { return nil }; return { lyrics.line_ = v }
            case "last-lit": guard let v: Int = Bridge.read(json) else { return nil }; return { lyrics.lastLit_ = v }
            case "now": guard let v: Int = Bridge.read(json) else { return nil }; return { lyrics.now_ = v }
            case "watched": guard let v: Bool = Bridge.read(json) else { return nil }; return { lyrics.watched_ = v }
            case "source": guard let v: String = Bridge.read(json) else { return nil }; return { lyrics.source_ = v }
            case "writers": guard let v: String = Bridge.read(json) else { return nil }; return { lyrics.writers_ = v }
            case "note": guard let v: String = Bridge.read(json) else { return nil }; return { lyrics.note_ = v }
            case "searching": guard let v: Bool = Bridge.read(json) else { return nil }; return { lyrics.searching_ = v }
            case "offset": guard let v: Int = Bridge.read(json) else { return nil }; return { lyrics.offset_ = v }
            case "effect": guard let v: Int = Bridge.read(json) else { return nil }; return { lyrics.effect_ = v }
            case "size": guard let v: Double = Bridge.read(json) else { return nil }; return { lyrics.size_ = v }
            case "spacing": guard let v: Double = Bridge.read(json) else { return nil }; return { lyrics.spacing_ = v }
            case "align": guard let v: Int = Bridge.read(json) else { return nil }; return { lyrics.align_ = v }
            case "neutral": guard let v: Bool = Bridge.read(json) else { return nil }; return { lyrics.neutral_ = v }
            case "brighter": guard let v: Bool = Bridge.read(json) else { return nil }; return { lyrics.brighter_ = v }
            case "echo-always": guard let v: Bool = Bridge.read(json) else { return nil }; return { lyrics.echoAlways_ = v }
            case "tap-to-seek": guard let v: Bool = Bridge.read(json) else { return nil }; return { lyrics.tapToSeek_ = v }
            case "blur": guard let v: Bool = Bridge.read(json) else { return nil }; return { lyrics.blur_ = v }
            case "auto-scroll": guard let v: Bool = Bridge.read(json) else { return nil }; return { lyrics.autoScroll_ = v }
            case "singer-sides": guard let v: Bool = Bridge.read(json) else { return nil }; return { lyrics.singerSides_ = v }
            case "syllables": guard let v: Bool = Bridge.read(json) else { return nil }; return { lyrics.syllables_ = v }
            case "translate": guard let v: Bool = Bridge.read(json) else { return nil }; return { lyrics.translate_ = v }
            case "romanize": guard let v: Bool = Bridge.read(json) else { return nil }; return { lyrics.romanize_ = v }
            case "translating": guard let v: Bool = Bridge.read(json) else { return nil }; return { lyrics.translating_ = v }
            case "ink": guard let v: UInt32 = Bridge.read(json) else { return nil }; return { lyrics.ink = v }
            case "dim": guard let v: Double = Bridge.read(json) else { return nil }; return { lyrics.dim = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Match {
        fileprivate var state_: Int = 0
        var state: Int { get { state_ } set { state_ = newValue; Bridge.set("Match.state", newValue) } }
        fileprivate var message_: String = ""
        var message: String { get { message_ } set { message_ = newValue; Bridge.set("Match.message", newValue) } }
        fileprivate var song_: Song = Song()
        var song: Song { get { song_ } set { song_ = newValue; Bridge.set("Match.song", newValue) } }
        fileprivate var album_: String = ""
        var album: String { get { album_ } set { album_ = newValue; Bridge.set("Match.album", newValue) } }
        fileprivate var sure_: String = ""
        var sure: String { get { sure_ } set { sure_ = newValue; Bridge.set("Match.sure", newValue) } }
        fileprivate var others_: [Song] = []
        var others: [Song] { get { others_ } set { others_ = newValue; Bridge.set("Match.others", newValue) } }
        fileprivate var unsure_: Bool = false
        var unsure: Bool { get { unsure_ } set { unsure_ = newValue; Bridge.set("Match.unsure", newValue) } }
        fileprivate var resolving_: Bool = false
        var resolving: Bool { get { resolving_ } set { resolving_ = newValue; Bridge.set("Match.resolving", newValue) } }
        fileprivate var scanned_: Bool = false
        var scanned: Bool { get { scanned_ } set { scanned_ = newValue; Bridge.set("Match.scanned", newValue) } }
        fileprivate var playable_: Bool = false
        var playable: Bool { get { playable_ } set { playable_ = newValue; Bridge.set("Match.playable", newValue) } }
        fileprivate var liked_: Bool = false
        var liked: Bool { get { liked_ } set { liked_ = newValue; Bridge.set("Match.liked", newValue) } }
        fileprivate var leaving_: Bool = false
        var leaving: Bool { get { leaving_ } set { leaving_ = newValue; Bridge.set("Match.leaving", newValue) } }
        fileprivate var retry_: Bool = false
        var retry: Bool { get { retry_ } set { retry_ = newValue; Bridge.set("Match.retry", newValue) } }
        fileprivate var past_: Bool = false
        var past: Bool { get { past_ } set { past_ = newValue; Bridge.set("Match.past", newValue) } }
        fileprivate var days_: [Day] = []
        var days: [Day] { get { days_ } set { days_ = newValue; Bridge.set("Match.days", newValue) } }
        func pick(_ v0: Int) { Bridge.call("Match.pick", [v0]) }
        func leave() { Bridge.call("Match.leave", []) }
        func listenAgain() { Bridge.call("Match.listen-again", []) }
        func play() { Bridge.call("Match.play", []) }
        func like() { Bridge.call("Match.like", []) }
        func search() { Bridge.call("Match.search", []) }
        func again() { Bridge.call("Match.again", []) }
        func close() { Bridge.call("Match.close", []) }
        func load() { Bridge.call("Match.load", []) }
        func playPast(_ v0: String) { Bridge.call("Match.play-past", [v0]) }
        func forget(_ v0: String) { Bridge.call("Match.forget", [v0]) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "state": guard let v: Int = Bridge.read(json) else { return nil }; return { match.state_ = v }
            case "message": guard let v: String = Bridge.read(json) else { return nil }; return { match.message_ = v }
            case "song": guard let v: Song = Bridge.read(json) else { return nil }; return { match.song_ = v }
            case "album": guard let v: String = Bridge.read(json) else { return nil }; return { match.album_ = v }
            case "sure": guard let v: String = Bridge.read(json) else { return nil }; return { match.sure_ = v }
            case "others": guard let v: [Song] = Bridge.read(json) else { return nil }; return { match.others_ = v }
            case "unsure": guard let v: Bool = Bridge.read(json) else { return nil }; return { match.unsure_ = v }
            case "resolving": guard let v: Bool = Bridge.read(json) else { return nil }; return { match.resolving_ = v }
            case "scanned": guard let v: Bool = Bridge.read(json) else { return nil }; return { match.scanned_ = v }
            case "playable": guard let v: Bool = Bridge.read(json) else { return nil }; return { match.playable_ = v }
            case "liked": guard let v: Bool = Bridge.read(json) else { return nil }; return { match.liked_ = v }
            case "leaving": guard let v: Bool = Bridge.read(json) else { return nil }; return { match.leaving_ = v }
            case "retry": guard let v: Bool = Bridge.read(json) else { return nil }; return { match.retry_ = v }
            case "past": guard let v: Bool = Bridge.read(json) else { return nil }; return { match.past_ = v }
            case "days": guard let v: [Day] = Bridge.read(json) else { return nil }; return { match.days_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Mini {
        fileprivate var kind_: MiniKind = MiniKind.expressive
        var kind: MiniKind { get { kind_ } set { kind_ = newValue; Bridge.set("Mini.kind", newValue) } }
        fileprivate var back_: MiniBack = MiniBack.themed
        var back: MiniBack { get { back_ } set { back_ = newValue; Bridge.set("Mini.back", newValue) } }
        fileprivate var videos_: Bool = false
        var videos: Bool { get { videos_ } set { videos_ = newValue; Bridge.set("Mini.videos", newValue) } }
        fileprivate var add_: Bool = false
        var add: Bool { get { add_ } set { add_ = newValue; Bridge.set("Mini.add", newValue) } }
        fileprivate var like_: Bool = false
        var like: Bool { get { like_ } set { like_ = newValue; Bridge.set("Mini.like", newValue) } }
        fileprivate var follow_: Bool = false
        var follow: Bool { get { follow_ } set { follow_ = newValue; Bridge.set("Mini.follow", newValue) } }
        fileprivate var cookie_: Bool = false
        var cookie: Bool { get { cookie_ } set { cookie_ = newValue; Bridge.set("Mini.cookie", newValue) } }
        fileprivate var spin_: Bool = false
        var spin: Bool { get { spin_ } set { spin_ = newValue; Bridge.set("Mini.spin", newValue) } }
        fileprivate var ring_: Bool = false
        var ring: Bool { get { ring_ } set { ring_ = newValue; Bridge.set("Mini.ring", newValue) } }
        fileprivate var tapCover_: Bool = false
        var tapCover: Bool { get { tapCover_ } set { tapCover_ = newValue; Bridge.set("Mini.tap-cover", newValue) } }
        fileprivate var keyPrevious_: Bool = false
        var keyPrevious: Bool { get { keyPrevious_ } set { keyPrevious_ = newValue; Bridge.set("Mini.key-previous", newValue) } }
        fileprivate var keyPlay_: Bool = false
        var keyPlay: Bool { get { keyPlay_ } set { keyPlay_ = newValue; Bridge.set("Mini.key-play", newValue) } }
        fileprivate var keyNext_: Bool = false
        var keyNext: Bool { get { keyNext_ } set { keyNext_ = newValue; Bridge.set("Mini.key-next", newValue) } }
        fileprivate var keyAdd_: Bool = false
        var keyAdd: Bool { get { keyAdd_ } set { keyAdd_ = newValue; Bridge.set("Mini.key-add", newValue) } }
        fileprivate var keyFollow_: Bool = false
        var keyFollow: Bool { get { keyFollow_ } set { keyFollow_ = newValue; Bridge.set("Mini.key-follow", newValue) } }
        fileprivate var keyLike_: Bool = false
        var keyLike: Bool { get { keyLike_ } set { keyLike_ = newValue; Bridge.set("Mini.key-like", newValue) } }
        fileprivate var swipe_: Double = 0.0
        var swipe: Double { get { swipe_ } set { swipe_ = newValue; Bridge.set("Mini.swipe", newValue) } }
        fileprivate var swipeCover_: Bool = false
        var swipeCover: Bool { get { swipeCover_ } set { swipeCover_ = newValue; Bridge.set("Mini.swipe-cover", newValue) } }
        fileprivate(set) var reach: Double = 0.0
        fileprivate var guest_: Bool = false
        var guest: Bool { get { guest_ } set { guest_ = newValue; Bridge.set("Mini.guest", newValue) } }
        fileprivate var canFollow_: Bool = false
        var canFollow: Bool { get { canFollow_ } set { canFollow_ = newValue; Bridge.set("Mini.can-follow", newValue) } }
        fileprivate var followed_: Bool = false
        var followed: Bool { get { followed_ } set { followed_ = newValue; Bridge.set("Mini.followed", newValue) } }
        fileprivate var loaded_: Double = 0.0
        var loaded: Double { get { loaded_ } set { loaded_ = newValue; Bridge.set("Mini.loaded", newValue) } }
        fileprivate var mix_: Double = 0.0
        var mix: Double { get { mix_ } set { mix_ = newValue; Bridge.set("Mini.mix", newValue) } }
        fileprivate(set) var muted: Bool = false
        fileprivate(set) var canNext: Bool = false
        fileprivate(set) var canPrevious: Bool = false
        fileprivate(set) var hasPrevious: Bool = false
        fileprivate(set) var expressive: Bool = false
        fileprivate(set) var flat: Bool = false
        fileprivate(set) var height: Double = 0.0
        fileprivate(set) var side: Double = 0.0
        fileprivate(set) var gap: Double = 0.0
        fileprivate(set) var round: Double = 0.0
        fileprivate(set) var fill: UInt32 = 0
        fileprivate(set) var ink: UInt32 = 0
        fileprivate(set) var likeInk: UInt32 = 0
        func toggleFollow() { Bridge.call("Mini.toggle-follow", []) }
        func pressPlay() { Bridge.call("Mini.press-play", []) }
        func addSong() { Bridge.call("Mini.add-song", []) }
        func playLabel() async -> String { await Bridge.ask("Mini.play-label", [], or: "") }
        func playIcon() async -> Picture { await Bridge.ask("Mini.play-icon", [], or: Picture()) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "kind": guard let v: MiniKind = Bridge.read(json) else { return nil }; return { mini.kind_ = v }
            case "back": guard let v: MiniBack = Bridge.read(json) else { return nil }; return { mini.back_ = v }
            case "videos": guard let v: Bool = Bridge.read(json) else { return nil }; return { mini.videos_ = v }
            case "add": guard let v: Bool = Bridge.read(json) else { return nil }; return { mini.add_ = v }
            case "like": guard let v: Bool = Bridge.read(json) else { return nil }; return { mini.like_ = v }
            case "follow": guard let v: Bool = Bridge.read(json) else { return nil }; return { mini.follow_ = v }
            case "cookie": guard let v: Bool = Bridge.read(json) else { return nil }; return { mini.cookie_ = v }
            case "spin": guard let v: Bool = Bridge.read(json) else { return nil }; return { mini.spin_ = v }
            case "ring": guard let v: Bool = Bridge.read(json) else { return nil }; return { mini.ring_ = v }
            case "tap-cover": guard let v: Bool = Bridge.read(json) else { return nil }; return { mini.tapCover_ = v }
            case "key-previous": guard let v: Bool = Bridge.read(json) else { return nil }; return { mini.keyPrevious_ = v }
            case "key-play": guard let v: Bool = Bridge.read(json) else { return nil }; return { mini.keyPlay_ = v }
            case "key-next": guard let v: Bool = Bridge.read(json) else { return nil }; return { mini.keyNext_ = v }
            case "key-add": guard let v: Bool = Bridge.read(json) else { return nil }; return { mini.keyAdd_ = v }
            case "key-follow": guard let v: Bool = Bridge.read(json) else { return nil }; return { mini.keyFollow_ = v }
            case "key-like": guard let v: Bool = Bridge.read(json) else { return nil }; return { mini.keyLike_ = v }
            case "swipe": guard let v: Double = Bridge.read(json) else { return nil }; return { mini.swipe_ = v }
            case "swipe-cover": guard let v: Bool = Bridge.read(json) else { return nil }; return { mini.swipeCover_ = v }
            case "reach": guard let v: Double = Bridge.read(json) else { return nil }; return { mini.reach = v }
            case "guest": guard let v: Bool = Bridge.read(json) else { return nil }; return { mini.guest_ = v }
            case "can-follow": guard let v: Bool = Bridge.read(json) else { return nil }; return { mini.canFollow_ = v }
            case "followed": guard let v: Bool = Bridge.read(json) else { return nil }; return { mini.followed_ = v }
            case "loaded": guard let v: Double = Bridge.read(json) else { return nil }; return { mini.loaded_ = v }
            case "mix": guard let v: Double = Bridge.read(json) else { return nil }; return { mini.mix_ = v }
            case "muted": guard let v: Bool = Bridge.read(json) else { return nil }; return { mini.muted = v }
            case "can-next": guard let v: Bool = Bridge.read(json) else { return nil }; return { mini.canNext = v }
            case "can-previous": guard let v: Bool = Bridge.read(json) else { return nil }; return { mini.canPrevious = v }
            case "has-previous": guard let v: Bool = Bridge.read(json) else { return nil }; return { mini.hasPrevious = v }
            case "expressive": guard let v: Bool = Bridge.read(json) else { return nil }; return { mini.expressive = v }
            case "flat": guard let v: Bool = Bridge.read(json) else { return nil }; return { mini.flat = v }
            case "height": guard let v: Double = Bridge.read(json) else { return nil }; return { mini.height = v }
            case "side": guard let v: Double = Bridge.read(json) else { return nil }; return { mini.side = v }
            case "gap": guard let v: Double = Bridge.read(json) else { return nil }; return { mini.gap = v }
            case "round": guard let v: Double = Bridge.read(json) else { return nil }; return { mini.round = v }
            case "fill": guard let v: UInt32 = Bridge.read(json) else { return nil }; return { mini.fill = v }
            case "ink": guard let v: UInt32 = Bridge.read(json) else { return nil }; return { mini.ink = v }
            case "like-ink": guard let v: UInt32 = Bridge.read(json) else { return nil }; return { mini.likeInk = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Mix {
        fileprivate var mode_: Transition = Transition.none
        var mode: Transition { get { mode_ } set { mode_ = newValue; Bridge.set("Mix.mode", newValue) } }
        fileprivate var preset_: Int = 0
        var preset: Int { get { preset_ } set { preset_ = newValue; Bridge.set("Mix.preset", newValue) } }
        fileprivate var crossfade_: Double = 0.0
        var crossfade: Double { get { crossfade_ } set { crossfade_ = newValue; Bridge.set("Mix.crossfade", newValue) } }
        fileprivate var skipFade_: Bool = false
        var skipFade: Bool { get { skipFade_ } set { skipFade_ = newValue; Bridge.set("Mix.skip-fade", newValue) } }
        fileprivate var skipLength_: Double = 0.0
        var skipLength: Double { get { skipLength_ } set { skipLength_ = newValue; Bridge.set("Mix.skip-length", newValue) } }
        fileprivate var skipAfter_: Double = 0.0
        var skipAfter: Double { get { skipAfter_ } set { skipAfter_ = newValue; Bridge.set("Mix.skip-after", newValue) } }
        fileprivate(set) var skipWait: Int = 0
        fileprivate var skipSilence_: Bool = false
        var skipSilence: Bool { get { skipSilence_ } set { skipSilence_ = newValue; Bridge.set("Mix.skip-silence", newValue) } }
        fileprivate var loudness_: Bool = false
        var loudness: Bool { get { loudness_ } set { loudness_ = newValue; Bridge.set("Mix.loudness", newValue) } }
        fileprivate var outros_: Bool = false
        var outros: Bool { get { outros_ } set { outros_ = newValue; Bridge.set("Mix.outros", newValue) } }
        fileprivate var gapless_: Bool = false
        var gapless: Bool { get { gapless_ } set { gapless_ = newValue; Bridge.set("Mix.gapless", newValue) } }
        fileprivate var parts_: Bool = false
        var parts: Bool { get { parts_ } set { parts_ = newValue; Bridge.set("Mix.parts", newValue) } }
        fileprivate var mid_: Bool = false
        var mid: Bool { get { mid_ } set { mid_ = newValue; Bridge.set("Mix.mid", newValue) } }
        fileprivate var pick_: Int = 0
        var pick: Int { get { pick_ } set { pick_ = newValue; Bridge.set("Mix.pick", newValue) } }
        fileprivate var partsNote_: String = ""
        var partsNote: String { get { partsNote_ } set { partsNote_ = newValue; Bridge.set("Mix.parts-note", newValue) } }
        fileprivate var autopilot_: Bool = false
        var autopilot: Bool { get { autopilot_ } set { autopilot_ = newValue; Bridge.set("Mix.autopilot", newValue) } }
        fileprivate var energy_: Double = 0.0
        var energy: Double { get { energy_ } set { energy_ = newValue; Bridge.set("Mix.energy", newValue) } }
        fileprivate var autopilotNote_: String = ""
        var autopilotNote: String { get { autopilotNote_ } set { autopilotNote_ = newValue; Bridge.set("Mix.autopilot-note", newValue) } }
        fileprivate var technique_: Int = 0
        var technique: Int { get { technique_ } set { technique_ = newValue; Bridge.set("Mix.technique", newValue) } }
        fileprivate var length_: Double = 0.0
        var length: Double { get { length_ } set { length_ = newValue; Bridge.set("Mix.length", newValue) } }
        fileprivate var beatMatch_: Bool = false
        var beatMatch: Bool { get { beatMatch_ } set { beatMatch_ = newValue; Bridge.set("Mix.beat-match", newValue) } }
        fileprivate var tempo_: Double = 0.0
        var tempo: Double { get { tempo_ } set { tempo_ = newValue; Bridge.set("Mix.tempo", newValue) } }
        fileprivate var harmonic_: Bool = false
        var harmonic: Bool { get { harmonic_ } set { harmonic_ = newValue; Bridge.set("Mix.harmonic", newValue) } }
        fileprivate var effects_: Bool = false
        var effects: Bool { get { effects_ } set { effects_ = newValue; Bridge.set("Mix.effects", newValue) } }
        fileprivate var intensity_: Double = 0.0
        var intensity: Double { get { intensity_ } set { intensity_ = newValue; Bridge.set("Mix.intensity", newValue) } }
        func partsChanged() { Bridge.call("Mix.parts-changed", []) }
        func tune() { Bridge.call("Mix.tune", []) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "mode": guard let v: Transition = Bridge.read(json) else { return nil }; return { mix.mode_ = v }
            case "preset": guard let v: Int = Bridge.read(json) else { return nil }; return { mix.preset_ = v }
            case "crossfade": guard let v: Double = Bridge.read(json) else { return nil }; return { mix.crossfade_ = v }
            case "skip-fade": guard let v: Bool = Bridge.read(json) else { return nil }; return { mix.skipFade_ = v }
            case "skip-length": guard let v: Double = Bridge.read(json) else { return nil }; return { mix.skipLength_ = v }
            case "skip-after": guard let v: Double = Bridge.read(json) else { return nil }; return { mix.skipAfter_ = v }
            case "skip-wait": guard let v: Int = Bridge.read(json) else { return nil }; return { mix.skipWait = v }
            case "skip-silence": guard let v: Bool = Bridge.read(json) else { return nil }; return { mix.skipSilence_ = v }
            case "loudness": guard let v: Bool = Bridge.read(json) else { return nil }; return { mix.loudness_ = v }
            case "outros": guard let v: Bool = Bridge.read(json) else { return nil }; return { mix.outros_ = v }
            case "gapless": guard let v: Bool = Bridge.read(json) else { return nil }; return { mix.gapless_ = v }
            case "parts": guard let v: Bool = Bridge.read(json) else { return nil }; return { mix.parts_ = v }
            case "mid": guard let v: Bool = Bridge.read(json) else { return nil }; return { mix.mid_ = v }
            case "pick": guard let v: Int = Bridge.read(json) else { return nil }; return { mix.pick_ = v }
            case "parts-note": guard let v: String = Bridge.read(json) else { return nil }; return { mix.partsNote_ = v }
            case "autopilot": guard let v: Bool = Bridge.read(json) else { return nil }; return { mix.autopilot_ = v }
            case "energy": guard let v: Double = Bridge.read(json) else { return nil }; return { mix.energy_ = v }
            case "autopilot-note": guard let v: String = Bridge.read(json) else { return nil }; return { mix.autopilotNote_ = v }
            case "technique": guard let v: Int = Bridge.read(json) else { return nil }; return { mix.technique_ = v }
            case "length": guard let v: Double = Bridge.read(json) else { return nil }; return { mix.length_ = v }
            case "beat-match": guard let v: Bool = Bridge.read(json) else { return nil }; return { mix.beatMatch_ = v }
            case "tempo": guard let v: Double = Bridge.read(json) else { return nil }; return { mix.tempo_ = v }
            case "harmonic": guard let v: Bool = Bridge.read(json) else { return nil }; return { mix.harmonic_ = v }
            case "effects": guard let v: Bool = Bridge.read(json) else { return nil }; return { mix.effects_ = v }
            case "intensity": guard let v: Double = Bridge.read(json) else { return nil }; return { mix.intensity_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Mixing {
        fileprivate var ready_: Bool = false
        var ready: Bool { get { ready_ } set { ready_ = newValue; Bridge.set("Mixing.ready", newValue) } }
        fileprivate var missing_: String = ""
        var missing: String { get { missing_ } set { missing_ = newValue; Bridge.set("Mixing.missing", newValue) } }
        fileprivate var live_: Bool = false
        var live: Bool { get { live_ } set { live_ = newValue; Bridge.set("Mixing.live", newValue) } }
        fileprivate var moves_: Int = 0
        var moves: Int { get { moves_ } set { moves_ = newValue; Bridge.set("Mixing.moves", newValue) } }
        fileprivate var revision_: Int = 0
        var revision: Int { get { revision_ } set { revision_ = newValue; Bridge.set("Mixing.revision", newValue) } }
        fileprivate var bars_: Int = 0
        var bars: Int { get { bars_ } set { bars_ = newValue; Bridge.set("Mixing.bars", newValue) } }
        fileprivate var look_: Int = 0
        var look: Int { get { look_ } set { look_ = newValue; Bridge.set("Mixing.look", newValue) } }
        fileprivate var volume_: Int = 0
        var volume: Int { get { volume_ } set { volume_ = newValue; Bridge.set("Mixing.volume", newValue) } }
        fileprivate var eq_: Int = 0
        var eq: Int { get { eq_ } set { eq_ = newValue; Bridge.set("Mixing.eq", newValue) } }
        fileprivate var effect_: Int = 0
        var effect: Int { get { effect_ } set { effect_ = newValue; Bridge.set("Mixing.effect", newValue) } }
        fileprivate var grid_: [Double] = []
        var grid: [Double] { get { grid_ } set { grid_ = newValue; Bridge.set("Mixing.grid", newValue) } }
        fileprivate var playhead_: Double = 0.0
        var playhead: Double { get { playhead_ } set { playhead_ = newValue; Bridge.set("Mixing.playhead", newValue) } }
        fileprivate(set) var span: Double = 0.0
        func shape(_ v0: Int, _ v1: Int, _ v2: Double, _ v3: Double, _ v4: Int) async -> String { await Bridge.ask("Mixing.shape", [v0, v1, v2, v3, v4], or: "") }
        func setBars(_ v0: Int) { Bridge.call("Mixing.set-bars", [v0]) }
        func chooseLook(_ v0: Int) { Bridge.call("Mixing.choose-look", [v0]) }
        func choose(_ v0: Int, _ v1: Int) { Bridge.call("Mixing.choose", [v0, v1]) }
        func nudge(_ v0: Int, _ v1: Int) { Bridge.call("Mixing.nudge", [v0, v1]) }
        func listen() { Bridge.call("Mixing.listen", []) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "ready": guard let v: Bool = Bridge.read(json) else { return nil }; return { mixing.ready_ = v }
            case "missing": guard let v: String = Bridge.read(json) else { return nil }; return { mixing.missing_ = v }
            case "live": guard let v: Bool = Bridge.read(json) else { return nil }; return { mixing.live_ = v }
            case "moves": guard let v: Int = Bridge.read(json) else { return nil }; return { mixing.moves_ = v }
            case "revision": guard let v: Int = Bridge.read(json) else { return nil }; return { mixing.revision_ = v }
            case "bars": guard let v: Int = Bridge.read(json) else { return nil }; return { mixing.bars_ = v }
            case "look": guard let v: Int = Bridge.read(json) else { return nil }; return { mixing.look_ = v }
            case "volume": guard let v: Int = Bridge.read(json) else { return nil }; return { mixing.volume_ = v }
            case "eq": guard let v: Int = Bridge.read(json) else { return nil }; return { mixing.eq_ = v }
            case "effect": guard let v: Int = Bridge.read(json) else { return nil }; return { mixing.effect_ = v }
            case "grid": guard let v: [Double] = Bridge.read(json) else { return nil }; return { mixing.grid_ = v }
            case "playhead": guard let v: Double = Bridge.read(json) else { return nil }; return { mixing.playhead_ = v }
            case "span": guard let v: Double = Bridge.read(json) else { return nil }; return { mixing.span = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Motion {
        fileprivate var covers_: Bool = false
        var covers: Bool { get { covers_ } set { covers_ = newValue; Bridge.set("Motion.covers", newValue) } }
        fileprivate var videos_: Bool = false
        var videos: Bool { get { videos_ } set { videos_ = newValue; Bridge.set("Motion.videos", newValue) } }
        fileprivate var artists_: Bool = false
        var artists: Bool { get { artists_ } set { artists_ = newValue; Bridge.set("Motion.artists", newValue) } }
        fileprivate var artistVideos_: Bool = false
        var artistVideos: Bool { get { artistVideos_ } set { artistVideos_ = newValue; Bridge.set("Motion.artist-videos", newValue) } }
        fileprivate var space_: String = ""
        var space: String { get { space_ } set { space_ = newValue; Bridge.set("Motion.space", newValue) } }
        func changedOptions() { Bridge.call("Motion.changed-options", []) }
        func clear() { Bridge.call("Motion.clear", []) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "covers": guard let v: Bool = Bridge.read(json) else { return nil }; return { motion.covers_ = v }
            case "videos": guard let v: Bool = Bridge.read(json) else { return nil }; return { motion.videos_ = v }
            case "artists": guard let v: Bool = Bridge.read(json) else { return nil }; return { motion.artists_ = v }
            case "artist-videos": guard let v: Bool = Bridge.read(json) else { return nil }; return { motion.artistVideos_ = v }
            case "space": guard let v: String = Bridge.read(json) else { return nil }; return { motion.space_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Nav {
        fileprivate var resting_: Bool = false
        var resting: Bool { get { resting_ } set { resting_ = newValue; Bridge.set("Nav.resting", newValue) } }
        fileprivate var starting_: Bool = false
        var starting: Bool { get { starting_ } set { starting_ = newValue; Bridge.set("Nav.starting", newValue) } }
        fileprivate var drawn_: Bool = false
        var drawn: Bool { get { drawn_ } set { drawn_ = newValue; Bridge.set("Nav.drawn", newValue) } }
        fileprivate var version_: String = ""
        var version: String { get { version_ } set { version_ = newValue; Bridge.set("Nav.version", newValue) } }
        fileprivate var page_: Page = Page.home
        var page: Page { get { page_ } set { page_ = newValue; Bridge.set("Nav.page", newValue) } }
        fileprivate var full_: Bool = false
        var full: Bool { get { full_ } set { full_ = newValue; Bridge.set("Nav.full", newValue) } }
        fileprivate var item_: Item = Item()
        var item: Item { get { item_ } set { item_ = newValue; Bridge.set("Nav.item", newValue) } }
        fileprivate var expanded_: Bool = false
        var expanded: Bool { get { expanded_ } set { expanded_ = newValue; Bridge.set("Nav.expanded", newValue) } }
        fileprivate var risen_: Bool = false
        var risen: Bool { get { risen_ } set { risen_ = newValue; Bridge.set("Nav.risen", newValue) } }
        fileprivate var touches_: Int = 0
        var touches: Int { get { touches_ } set { touches_ = newValue; Bridge.set("Nav.touches", newValue) } }
        fileprivate var drawer_: Bool = false
        var drawer: Bool { get { drawer_ } set { drawer_ = newValue; Bridge.set("Nav.drawer", newValue) } }
        fileprivate var menu_: Bool = false
        var menu: Bool { get { menu_ } set { menu_ = newValue; Bridge.set("Nav.menu", newValue) } }
        fileprivate var subject_: Item = Item()
        var subject: Item { get { subject_ } set { subject_ = newValue; Bridge.set("Nav.subject", newValue) } }
        fileprivate var menuX_: Double = 0.0
        var menuX: Double { get { menuX_ } set { menuX_ = newValue; Bridge.set("Nav.menu-x", newValue) } }
        fileprivate var menuY_: Double = 0.0
        var menuY: Double { get { menuY_ } set { menuY_ = newValue; Bridge.set("Nav.menu-y", newValue) } }
        fileprivate var about_: About = About()
        var about: About { get { about_ } set { about_ = newValue; Bridge.set("Nav.about", newValue) } }
        fileprivate var menuPlayer_: Bool = false
        var menuPlayer: Bool { get { menuPlayer_ } set { menuPlayer_ = newValue; Bridge.set("Nav.menu-player", newValue) } }
        fileprivate var menuTiles_: [MenuEntry] = []
        var menuTiles: [MenuEntry] { get { menuTiles_ } set { menuTiles_ = newValue; Bridge.set("Nav.menu-tiles", newValue) } }
        fileprivate var menuGroups_: [MenuGroup] = []
        var menuGroups: [MenuGroup] { get { menuGroups_ } set { menuGroups_ = newValue; Bridge.set("Nav.menu-groups", newValue) } }
        fileprivate var coverSeen_: Bool = false
        var coverSeen: Bool { get { coverSeen_ } set { coverSeen_ = newValue; Bridge.set("Nav.cover-seen", newValue) } }
        fileprivate var dialog_: Dialog = Dialog.none
        var dialog: Dialog { get { dialog_ } set { dialog_ = newValue; Bridge.set("Nav.dialog", newValue) } }
        fileprivate var toast_: String = ""
        var toast: String { get { toast_ } set { toast_ = newValue; Bridge.set("Nav.toast", newValue) } }
        fileprivate var toastAction_: String = ""
        var toastAction: String { get { toastAction_ } set { toastAction_ = newValue; Bridge.set("Nav.toast-action", newValue) } }
        fileprivate var lifted_: Double = 0.0
        var lifted: Double { get { lifted_ } set { lifted_ = newValue; Bridge.set("Nav.lifted", newValue) } }
        fileprivate var toasts_: Int = 0
        var toasts: Int { get { toasts_ } set { toasts_ = newValue; Bridge.set("Nav.toasts", newValue) } }
        fileprivate var lyrics_: Bool = false
        var lyrics: Bool { get { lyrics_ } set { lyrics_ = newValue; Bridge.set("Nav.lyrics", newValue) } }
        fileprivate var queue_: Bool = false
        var queue: Bool { get { queue_ } set { queue_ = newValue; Bridge.set("Nav.queue", newValue) } }
        fileprivate var alone_: Bool = false
        var alone: Bool { get { alone_ } set { alone_ = newValue; Bridge.set("Nav.alone", newValue) } }
        fileprivate var textTools_: Bool = false
        var textTools: Bool { get { textTools_ } set { textTools_ = newValue; Bridge.set("Nav.text-tools", newValue) } }
        fileprivate var greeting_: String = ""
        var greeting: String { get { greeting_ } set { greeting_ = newValue; Bridge.set("Nav.greeting", newValue) } }
        fileprivate var setup_: Bool = false
        var setup: Bool { get { setup_ } set { setup_ = newValue; Bridge.set("Nav.setup", newValue) } }
        fileprivate var setupStep_: Int = 0
        var setupStep: Int { get { setupStep_ } set { setupStep_ = newValue; Bridge.set("Nav.setup-step", newValue) } }
        func setFull(_ v0: Bool) { Bridge.call("Nav.set-full", [v0]) }
        func visited() { Bridge.call("Nav.visited", []) }
        func back() { Bridge.call("Nav.back", []) }
        func buzz() { Bridge.call("Nav.buzz", []) }
        func menuOpened() { Bridge.call("Nav.menu-opened", []) }
        func key(_ v0: String, _ v1: Int, _ v2: Bool) async -> Bool { await Bridge.ask("Nav.key", [v0, v1, v2], or: false) }
        func act(_ v0: Action) { Bridge.call("Nav.act", [v0]) }
        func undo() { Bridge.call("Nav.undo", []) }
        func watching() { Bridge.call("Nav.watching", []) }
        func mini(_ v0: Bool) { Bridge.call("Nav.mini", [v0]) }
        func settingsChanged() { Bridge.call("Nav.settings-changed", []) }
        func setupDone() { Bridge.call("Nav.setup-done", []) }
        func hideBars(_ v0: Bool) { Bridge.call("Nav.hide-bars", [v0]) }
        func showArtist(_ v0: Song) { Bridge.call("Nav.show-artist", [v0]) }
        func showArtists(_ v0: Item) { Bridge.call("Nav.show-artists", [v0]) }
        func go(_ v0: Page) { Bridge.call("Nav.go", [v0]) }
        func show(_ v0: Item) { Bridge.call("Nav.show", [v0]) }
        func openMenu(_ v0: Song) { Bridge.call("Nav.open-menu", [v0]) }
        func share(_ v0: Item) { Bridge.call("Nav.share", [v0]) }
        func openPlayerMenu(_ v0: Double, _ v1: Double) { Bridge.call("Nav.open-player-menu", [v0, v1]) }
        func openMenuAt(_ v0: Item, _ v1: Double, _ v2: Double) { Bridge.call("Nav.open-menu-at", [v0, v1, v2]) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "resting": guard let v: Bool = Bridge.read(json) else { return nil }; return { nav.resting_ = v }
            case "starting": guard let v: Bool = Bridge.read(json) else { return nil }; return { nav.starting_ = v }
            case "drawn": guard let v: Bool = Bridge.read(json) else { return nil }; return { nav.drawn_ = v }
            case "version": guard let v: String = Bridge.read(json) else { return nil }; return { nav.version_ = v }
            case "page": guard let v: Page = Bridge.read(json) else { return nil }; return { nav.page_ = v }
            case "full": guard let v: Bool = Bridge.read(json) else { return nil }; return { nav.full_ = v }
            case "item": guard let v: Item = Bridge.read(json) else { return nil }; return { nav.item_ = v }
            case "expanded": guard let v: Bool = Bridge.read(json) else { return nil }; return { nav.expanded_ = v }
            case "risen": guard let v: Bool = Bridge.read(json) else { return nil }; return { nav.risen_ = v }
            case "touches": guard let v: Int = Bridge.read(json) else { return nil }; return { nav.touches_ = v }
            case "drawer": guard let v: Bool = Bridge.read(json) else { return nil }; return { nav.drawer_ = v }
            case "menu": guard let v: Bool = Bridge.read(json) else { return nil }; return { nav.menu_ = v }
            case "subject": guard let v: Item = Bridge.read(json) else { return nil }; return { nav.subject_ = v }
            case "menu-x": guard let v: Double = Bridge.read(json) else { return nil }; return { nav.menuX_ = v }
            case "menu-y": guard let v: Double = Bridge.read(json) else { return nil }; return { nav.menuY_ = v }
            case "about": guard let v: About = Bridge.read(json) else { return nil }; return { nav.about_ = v }
            case "menu-player": guard let v: Bool = Bridge.read(json) else { return nil }; return { nav.menuPlayer_ = v }
            case "menu-tiles": guard let v: [MenuEntry] = Bridge.read(json) else { return nil }; return { nav.menuTiles_ = v }
            case "menu-groups": guard let v: [MenuGroup] = Bridge.read(json) else { return nil }; return { nav.menuGroups_ = v }
            case "cover-seen": guard let v: Bool = Bridge.read(json) else { return nil }; return { nav.coverSeen_ = v }
            case "dialog": guard let v: Dialog = Bridge.read(json) else { return nil }; return { nav.dialog_ = v }
            case "toast": guard let v: String = Bridge.read(json) else { return nil }; return { nav.toast_ = v }
            case "toast-action": guard let v: String = Bridge.read(json) else { return nil }; return { nav.toastAction_ = v }
            case "lifted": guard let v: Double = Bridge.read(json) else { return nil }; return { nav.lifted_ = v }
            case "toasts": guard let v: Int = Bridge.read(json) else { return nil }; return { nav.toasts_ = v }
            case "lyrics": guard let v: Bool = Bridge.read(json) else { return nil }; return { nav.lyrics_ = v }
            case "queue": guard let v: Bool = Bridge.read(json) else { return nil }; return { nav.queue_ = v }
            case "alone": guard let v: Bool = Bridge.read(json) else { return nil }; return { nav.alone_ = v }
            case "text-tools": guard let v: Bool = Bridge.read(json) else { return nil }; return { nav.textTools_ = v }
            case "greeting": guard let v: String = Bridge.read(json) else { return nil }; return { nav.greeting_ = v }
            case "setup": guard let v: Bool = Bridge.read(json) else { return nil }; return { nav.setup_ = v }
            case "setup-step": guard let v: Int = Bridge.read(json) else { return nil }; return { nav.setupStep_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Outside {
        fileprivate var enabled_: Bool = false
        var enabled: Bool { get { enabled_ } set { enabled_ = newValue; Bridge.set("Outside.enabled", newValue) } }
        fileprivate var network_: Bool = false
        var network: Bool { get { network_ } set { network_ = newValue; Bridge.set("Outside.network", newValue) } }
        fileprivate var mcp_: Bool = false
        var mcp: Bool { get { mcp_ } set { mcp_ = newValue; Bridge.set("Outside.mcp", newValue) } }
        fileprivate var note_: String = ""
        var note: String { get { note_ } set { note_ = newValue; Bridge.set("Outside.note", newValue) } }
        fileprivate var clients_: [Choice] = []
        var clients: [Choice] { get { clients_ } set { clients_ = newValue; Bridge.set("Outside.clients", newValue) } }
        fileprivate var key_: String = ""
        var key: String { get { key_ } set { key_ = newValue; Bridge.set("Outside.key", newValue) } }
        func changedOptions() { Bridge.call("Outside.changed-options", []) }
        func add(_ v0: String) { Bridge.call("Outside.add", [v0]) }
        func revoke(_ v0: String) { Bridge.call("Outside.revoke", [v0]) }
        func copyKey() { Bridge.call("Outside.copy-key", []) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "enabled": guard let v: Bool = Bridge.read(json) else { return nil }; return { outside.enabled_ = v }
            case "network": guard let v: Bool = Bridge.read(json) else { return nil }; return { outside.network_ = v }
            case "mcp": guard let v: Bool = Bridge.read(json) else { return nil }; return { outside.mcp_ = v }
            case "note": guard let v: String = Bridge.read(json) else { return nil }; return { outside.note_ = v }
            case "clients": guard let v: [Choice] = Bridge.read(json) else { return nil }; return { outside.clients_ = v }
            case "key": guard let v: String = Bridge.read(json) else { return nil }; return { outside.key_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Past {
        fileprivate var days_: [Day] = []
        var days: [Day] { get { days_ } set { days_ = newValue; Bridge.set("Past.days", newValue) } }
        fileprivate var covers_: [Song] = []
        var covers: [Song] { get { covers_ } set { covers_ = newValue; Bridge.set("Past.covers", newValue) } }
        fileprivate var total_: Int = 0
        var total: Int { get { total_ } set { total_ = newValue; Bridge.set("Past.total", newValue) } }
        fileprivate var loading_: Bool = false
        var loading: Bool { get { loading_ } set { loading_ = newValue; Bridge.set("Past.loading", newValue) } }
        fileprivate var hasMore_: Bool = false
        var hasMore: Bool { get { hasMore_ } set { hasMore_ = newValue; Bridge.set("Past.has-more", newValue) } }
        fileprivate var query_: String = ""
        var query: String { get { query_ } set { query_ = newValue; Bridge.set("Past.query", newValue) } }
        fileprivate var sort_: Int = 0
        var sort: Int { get { sort_ } set { sort_ = newValue; Bridge.set("Past.sort", newValue) } }
        fileprivate var reverse_: Bool = false
        var reverse: Bool { get { reverse_ } set { reverse_ = newValue; Bridge.set("Past.reverse", newValue) } }
        fileprivate var picking_: Bool = false
        var picking: Bool { get { picking_ } set { picking_ = newValue; Bridge.set("Past.picking", newValue) } }
        fileprivate var picked_: Int = 0
        var picked: Int { get { picked_ } set { picked_ = newValue; Bridge.set("Past.picked", newValue) } }
        fileprivate var picksMade_: Int = 0
        var picksMade: Int { get { picksMade_ } set { picksMade_ = newValue; Bridge.set("Past.picks-made", newValue) } }
        func load() { Bridge.call("Past.load", []) }
        func more() { Bridge.call("Past.more", []) }
        func arrange() { Bridge.call("Past.arrange", []) }
        func play(_ v0: String) { Bridge.call("Past.play", [v0]) }
        func remove(_ v0: String) { Bridge.call("Past.remove", [v0]) }
        func pick(_ v0: String) { Bridge.call("Past.pick", [v0]) }
        func pickAll() { Bridge.call("Past.pick-all", []) }
        func pickNone() { Bridge.call("Past.pick-none", []) }
        func removePicked() { Bridge.call("Past.remove-picked", []) }
        func isPicked(_ v0: String, _ v1: Int) async -> Bool { await Bridge.ask("Past.is-picked", [v0, v1], or: false) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "days": guard let v: [Day] = Bridge.read(json) else { return nil }; return { past.days_ = v }
            case "covers": guard let v: [Song] = Bridge.read(json) else { return nil }; return { past.covers_ = v }
            case "total": guard let v: Int = Bridge.read(json) else { return nil }; return { past.total_ = v }
            case "loading": guard let v: Bool = Bridge.read(json) else { return nil }; return { past.loading_ = v }
            case "has-more": guard let v: Bool = Bridge.read(json) else { return nil }; return { past.hasMore_ = v }
            case "query": guard let v: String = Bridge.read(json) else { return nil }; return { past.query_ = v }
            case "sort": guard let v: Int = Bridge.read(json) else { return nil }; return { past.sort_ = v }
            case "reverse": guard let v: Bool = Bridge.read(json) else { return nil }; return { past.reverse_ = v }
            case "picking": guard let v: Bool = Bridge.read(json) else { return nil }; return { past.picking_ = v }
            case "picked": guard let v: Int = Bridge.read(json) else { return nil }; return { past.picked_ = v }
            case "picks-made": guard let v: Int = Bridge.read(json) else { return nil }; return { past.picksMade_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Player {
        fileprivate var songs_: [Song] = []
        var songs: [Song] { get { songs_ } set { songs_ = newValue; Bridge.set("Player.songs", newValue) } }
        fileprivate var current_: Int = 0
        var current: Int { get { current_ } set { current_ = newValue; Bridge.set("Player.current", newValue) } }
        fileprivate var playing_: Bool = false
        var playing: Bool { get { playing_ } set { playing_ = newValue; Bridge.set("Player.playing", newValue) } }
        fileprivate var progress_: Double = 0.0
        var progress: Double { get { progress_ } set { progress_ = newValue; Bridge.set("Player.progress", newValue) } }
        fileprivate var dragging_: Bool = false
        var dragging: Bool { get { dragging_ } set { dragging_ = newValue; Bridge.set("Player.dragging", newValue) } }
        fileprivate var seconds_: Int = 0
        var seconds: Int { get { seconds_ } set { seconds_ = newValue; Bridge.set("Player.seconds", newValue) } }
        fileprivate var liked_: Bool = false
        var liked: Bool { get { liked_ } set { liked_ = newValue; Bridge.set("Player.liked", newValue) } }
        fileprivate var shuffle_: Bool = false
        var shuffle: Bool { get { shuffle_ } set { shuffle_ = newValue; Bridge.set("Player.shuffle", newValue) } }
        fileprivate var repeat_: Int = 0
        var `repeat`: Int { get { repeat_ } set { repeat_ = newValue; Bridge.set("Player.repeat", newValue) } }
        fileprivate var volume_: Double = 0.0
        var volume: Double { get { volume_ } set { volume_ = newValue; Bridge.set("Player.volume", newValue) } }
        fileprivate var cover_: Picture = Picture()
        var cover: Picture { get { cover_ } set { cover_ = newValue; Bridge.set("Player.cover", newValue) } }
        fileprivate var film_: Picture = Picture()
        var film: Picture { get { film_ } set { film_ = newValue; Bridge.set("Player.film", newValue) } }
        fileprivate var hasVideo_: Bool = false
        var hasVideo: Bool { get { hasVideo_ } set { hasVideo_ = newValue; Bridge.set("Player.has-video", newValue) } }
        fileprivate var videoOn_: Bool = false
        var videoOn: Bool { get { videoOn_ } set { videoOn_ = newValue; Bridge.set("Player.video-on", newValue) } }
        fileprivate var videoBusy_: Bool = false
        var videoBusy: Bool { get { videoBusy_ } set { videoBusy_ = newValue; Bridge.set("Player.video-busy", newValue) } }
        fileprivate var video_: Picture = Picture()
        var video: Picture { get { video_ } set { video_ = newValue; Bridge.set("Player.video", newValue) } }
        fileprivate var canvas_: Picture = Picture()
        var canvas: Picture { get { canvas_ } set { canvas_ = newValue; Bridge.set("Player.canvas", newValue) } }
        fileprivate var canvasSoft_: Picture = Picture()
        var canvasSoft: Picture { get { canvasSoft_ } set { canvasSoft_ = newValue; Bridge.set("Player.canvas-soft", newValue) } }
        fileprivate var canvasHold_: Bool = false
        var canvasHold: Bool { get { canvasHold_ } set { canvasHold_ = newValue; Bridge.set("Player.canvas-hold", newValue) } }
        fileprivate var canvasLeft_: Picture = Picture()
        var canvasLeft: Picture { get { canvasLeft_ } set { canvasLeft_ = newValue; Bridge.set("Player.canvas-left", newValue) } }
        fileprivate(set) var canvasOn: Bool = false
        fileprivate(set) var canvasAlone: Bool = false
        fileprivate var canvasWanted_: Bool = false
        var canvasWanted: Bool { get { canvasWanted_ } set { canvasWanted_ = newValue; Bridge.set("Player.canvas-wanted", newValue) } }
        fileprivate(set) var canvasTall: Bool = false
        fileprivate var canvasBare_: Bool = false
        var canvasBare: Bool { get { canvasBare_ } set { canvasBare_ = newValue; Bridge.set("Player.canvas-bare", newValue) } }
        fileprivate var note_: String = ""
        var note: String { get { note_ } set { note_ = newValue; Bridge.set("Player.note", newValue) } }
        fileprivate var deck_: DeckInfo = DeckInfo()
        var deck: DeckInfo { get { deck_ } set { deck_ = newValue; Bridge.set("Player.deck", newValue) } }
        fileprivate var nextDeck_: DeckInfo = DeckInfo()
        var nextDeck: DeckInfo { get { nextDeck_ } set { nextDeck_ = newValue; Bridge.set("Player.next-deck", newValue) } }
        fileprivate var mixTitle_: String = ""
        var mixTitle: String { get { mixTitle_ } set { mixTitle_ = newValue; Bridge.set("Player.mix-title", newValue) } }
        fileprivate var mixNote_: String = ""
        var mixNote: String { get { mixNote_ } set { mixNote_ = newValue; Bridge.set("Player.mix-note", newValue) } }
        fileprivate var mixFacts_: [String] = []
        var mixFacts: [String] { get { mixFacts_ } set { mixFacts_ = newValue; Bridge.set("Player.mix-facts", newValue) } }
        fileprivate var hazeOdd_: Picture = Picture()
        var hazeOdd: Picture { get { hazeOdd_ } set { hazeOdd_ = newValue; Bridge.set("Player.haze-odd", newValue) } }
        fileprivate var hazeEven_: Picture = Picture()
        var hazeEven: Picture { get { hazeEven_ } set { hazeEven_ = newValue; Bridge.set("Player.haze-even", newValue) } }
        fileprivate var hazeSide_: Double = 0.0
        var hazeSide: Double { get { hazeSide_ } set { hazeSide_ = newValue; Bridge.set("Player.haze-side", newValue) } }
        fileprivate var mistOdd_: Picture = Picture()
        var mistOdd: Picture { get { mistOdd_ } set { mistOdd_ = newValue; Bridge.set("Player.mist-odd", newValue) } }
        fileprivate var mistEven_: Picture = Picture()
        var mistEven: Picture { get { mistEven_ } set { mistEven_ = newValue; Bridge.set("Player.mist-even", newValue) } }
        fileprivate(set) var song: Song = Song()
        fileprivate var waiting_: Bool = false
        var waiting: Bool { get { waiting_ } set { waiting_ = newValue; Bridge.set("Player.waiting", newValue) } }
        fileprivate(set) var before: Song = Song()
        fileprivate(set) var after: Song = Song()
        fileprivate(set) var upcoming: Int = 0
        func showVideo(_ v0: Bool) { Bridge.call("Player.show-video", [v0]) }
        func toggleCanvas() { Bridge.call("Player.toggle-canvas", []) }
        func toggle() { Bridge.call("Player.toggle", []) }
        func close() { Bridge.call("Player.close", []) }
        func seek(_ v0: Double) { Bridge.call("Player.seek", [v0]) }
        func jump(_ v0: Int) { Bridge.call("Player.jump", [v0]) }
        func play(_ v0: Int) { Bridge.call("Player.play", [v0]) }
        func skip(_ v0: Int) { Bridge.call("Player.skip", [v0]) }
        func change(_ v0: Int) { Bridge.call("Player.change", [v0]) }
        func like() { Bridge.call("Player.like", []) }
        func toggleShuffle() { Bridge.call("Player.toggle-shuffle", []) }
        func cycleRepeat() { Bridge.call("Player.cycle-repeat", []) }
        func setVolume(_ v0: Double) { Bridge.call("Player.set-volume", [v0]) }
        func start(_ v0: Item) { Bridge.call("Player.start", [v0]) }
        func radio(_ v0: Song) { Bridge.call("Player.radio", [v0]) }
        func playNext(_ v0: Song) { Bridge.call("Player.play-next", [v0]) }
        func enqueue(_ v0: Song) { Bridge.call("Player.enqueue", [v0]) }
        func move(_ v0: Int, _ v1: Int) { Bridge.call("Player.move", [v0, v1]) }
        func remove(_ v0: Int) { Bridge.call("Player.remove", [v0]) }
        func clear() { Bridge.call("Player.clear", []) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "songs": guard let v: [Song] = Bridge.read(json) else { return nil }; return { player.songs_ = v }
            case "current": guard let v: Int = Bridge.read(json) else { return nil }; return { player.current_ = v }
            case "playing": guard let v: Bool = Bridge.read(json) else { return nil }; return { player.playing_ = v }
            case "progress": guard let v: Double = Bridge.read(json) else { return nil }; return { player.progress_ = v }
            case "dragging": guard let v: Bool = Bridge.read(json) else { return nil }; return { player.dragging_ = v }
            case "seconds": guard let v: Int = Bridge.read(json) else { return nil }; return { player.seconds_ = v }
            case "liked": guard let v: Bool = Bridge.read(json) else { return nil }; return { player.liked_ = v }
            case "shuffle": guard let v: Bool = Bridge.read(json) else { return nil }; return { player.shuffle_ = v }
            case "repeat": guard let v: Int = Bridge.read(json) else { return nil }; return { player.repeat_ = v }
            case "volume": guard let v: Double = Bridge.read(json) else { return nil }; return { player.volume_ = v }
            case "cover": guard let v: Picture = Bridge.read(json) else { return nil }; return { player.cover_ = v }
            case "film": guard let v: Picture = Bridge.read(json) else { return nil }; return { player.film_ = v }
            case "has-video": guard let v: Bool = Bridge.read(json) else { return nil }; return { player.hasVideo_ = v }
            case "video-on": guard let v: Bool = Bridge.read(json) else { return nil }; return { player.videoOn_ = v }
            case "video-busy": guard let v: Bool = Bridge.read(json) else { return nil }; return { player.videoBusy_ = v }
            case "video": guard let v: Picture = Bridge.read(json) else { return nil }; return { player.video_ = v }
            case "canvas": guard let v: Picture = Bridge.read(json) else { return nil }; return { player.canvas_ = v }
            case "canvas-soft": guard let v: Picture = Bridge.read(json) else { return nil }; return { player.canvasSoft_ = v }
            case "canvas-hold": guard let v: Bool = Bridge.read(json) else { return nil }; return { player.canvasHold_ = v }
            case "canvas-left": guard let v: Picture = Bridge.read(json) else { return nil }; return { player.canvasLeft_ = v }
            case "canvas-on": guard let v: Bool = Bridge.read(json) else { return nil }; return { player.canvasOn = v }
            case "canvas-alone": guard let v: Bool = Bridge.read(json) else { return nil }; return { player.canvasAlone = v }
            case "canvas-wanted": guard let v: Bool = Bridge.read(json) else { return nil }; return { player.canvasWanted_ = v }
            case "canvas-tall": guard let v: Bool = Bridge.read(json) else { return nil }; return { player.canvasTall = v }
            case "canvas-bare": guard let v: Bool = Bridge.read(json) else { return nil }; return { player.canvasBare_ = v }
            case "note": guard let v: String = Bridge.read(json) else { return nil }; return { player.note_ = v }
            case "deck": guard let v: DeckInfo = Bridge.read(json) else { return nil }; return { player.deck_ = v }
            case "next-deck": guard let v: DeckInfo = Bridge.read(json) else { return nil }; return { player.nextDeck_ = v }
            case "mix-title": guard let v: String = Bridge.read(json) else { return nil }; return { player.mixTitle_ = v }
            case "mix-note": guard let v: String = Bridge.read(json) else { return nil }; return { player.mixNote_ = v }
            case "mix-facts": guard let v: [String] = Bridge.read(json) else { return nil }; return { player.mixFacts_ = v }
            case "haze-odd": guard let v: Picture = Bridge.read(json) else { return nil }; return { player.hazeOdd_ = v }
            case "haze-even": guard let v: Picture = Bridge.read(json) else { return nil }; return { player.hazeEven_ = v }
            case "haze-side": guard let v: Double = Bridge.read(json) else { return nil }; return { player.hazeSide_ = v }
            case "mist-odd": guard let v: Picture = Bridge.read(json) else { return nil }; return { player.mistOdd_ = v }
            case "mist-even": guard let v: Picture = Bridge.read(json) else { return nil }; return { player.mistEven_ = v }
            case "song": guard let v: Song = Bridge.read(json) else { return nil }; return { player.song = v }
            case "waiting": guard let v: Bool = Bridge.read(json) else { return nil }; return { player.waiting_ = v }
            case "before": guard let v: Song = Bridge.read(json) else { return nil }; return { player.before = v }
            case "after": guard let v: Song = Bridge.read(json) else { return nil }; return { player.after = v }
            case "upcoming": guard let v: Int = Bridge.read(json) else { return nil }; return { player.upcoming = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Podcasts {
        fileprivate var shelves_: [PodcastShelf] = []
        var shelves: [PodcastShelf] { get { shelves_ } set { shelves_ = newValue; Bridge.set("Podcasts.shelves", newValue) } }
        fileprivate var finding_: Bool = false
        var finding: Bool { get { finding_ } set { finding_ = newValue; Bridge.set("Podcasts.finding", newValue) } }
        fileprivate var inside_: Bool = false
        var inside: Bool { get { inside_ } set { inside_ = newValue; Bridge.set("Podcasts.inside", newValue) } }
        fileprivate var tab_: Int = 0
        var tab: Int { get { tab_ } set { tab_ = newValue; Bridge.set("Podcasts.tab", newValue) } }
        fileprivate var lists_: [Item] = []
        var lists: [Item] { get { lists_ } set { lists_ = newValue; Bridge.set("Podcasts.lists", newValue) } }
        fileprivate var shows_: [Item] = []
        var shows: [Item] { get { shows_ } set { shows_ = newValue; Bridge.set("Podcasts.shows", newValue) } }
        fileprivate var channels_: [Item] = []
        var channels: [Item] { get { channels_ } set { channels_ = newValue; Bridge.set("Podcasts.channels", newValue) } }
        fileprivate var going_: [Episode] = []
        var going: [Episode] { get { going_ } set { going_ = newValue; Bridge.set("Podcasts.going", newValue) } }
        fileprivate var kept_: [Episode] = []
        var kept: [Episode] { get { kept_ } set { kept_ = newValue; Bridge.set("Podcasts.kept", newValue) } }
        fileprivate var found_: [Episode] = []
        var found: [Episode] { get { found_ } set { found_ = newValue; Bridge.set("Podcasts.found", newValue) } }
        fileprivate var keptSort_: Int = 0
        var keptSort: Int { get { keptSort_ } set { keptSort_ = newValue; Bridge.set("Podcasts.kept-sort", newValue) } }
        fileprivate var keptDown_: Bool = false
        var keptDown: Bool { get { keptDown_ } set { keptDown_ = newValue; Bridge.set("Podcasts.kept-down", newValue) } }
        fileprivate var keptQuery_: String = ""
        var keptQuery: String { get { keptQuery_ } set { keptQuery_ = newValue; Bridge.set("Podcasts.kept-query", newValue) } }
        fileprivate var author_: String = ""
        var author: String { get { author_ } set { author_ = newValue; Bridge.set("Podcasts.author", newValue) } }
        fileprivate var hasAuthor_: Bool = false
        var hasAuthor: Bool { get { hasAuthor_ } set { hasAuthor_ = newValue; Bridge.set("Podcasts.has-author", newValue) } }
        fileprivate var about_: String = ""
        var about: String { get { about_ } set { about_ = newValue; Bridge.set("Podcasts.about", newValue) } }
        fileprivate var episodes_: [Episode] = []
        var episodes: [Episode] { get { episodes_ } set { episodes_ = newValue; Bridge.set("Podcasts.episodes", newValue) } }
        fileprivate var loading_: Bool = false
        var loading: Bool { get { loading_ } set { loading_ = newValue; Bridge.set("Podcasts.loading", newValue) } }
        fileprivate var more_: Bool = false
        var more: Bool { get { more_ } set { more_ = newValue; Bridge.set("Podcasts.more", newValue) } }
        fileprivate var error_: String = ""
        var error: String { get { error_ } set { error_ = newValue; Bridge.set("Podcasts.error", newValue) } }
        fileprivate var query_: String = ""
        var query: String { get { query_ } set { query_ = newValue; Bridge.set("Podcasts.query", newValue) } }
        func openShelf(_ v0: Int) { Bridge.call("Podcasts.open-shelf", [v0]) }
        func arrangeKept() { Bridge.call("Podcasts.arrange-kept", []) }
        func playKept(_ v0: Int) { Bridge.call("Podcasts.play-kept", [v0]) }
        func shuffleKept() { Bridge.call("Podcasts.shuffle-kept", []) }
        func playGoing(_ v0: Int) { Bridge.call("Podcasts.play-going", [v0]) }
        func playFound(_ v0: Int) { Bridge.call("Podcasts.play-found", [v0]) }
        func searchInside() { Bridge.call("Podcasts.search-inside", []) }
        func loadMore() { Bridge.call("Podcasts.load-more", []) }
        func retry() { Bridge.call("Podcasts.retry", []) }
        func play(_ v0: Int) { Bridge.call("Podcasts.play", [v0]) }
        func playLatest() { Bridge.call("Podcasts.play-latest", []) }
        func showAuthor() { Bridge.call("Podcasts.show-author", []) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "shelves": guard let v: [PodcastShelf] = Bridge.read(json) else { return nil }; return { podcasts.shelves_ = v }
            case "finding": guard let v: Bool = Bridge.read(json) else { return nil }; return { podcasts.finding_ = v }
            case "inside": guard let v: Bool = Bridge.read(json) else { return nil }; return { podcasts.inside_ = v }
            case "tab": guard let v: Int = Bridge.read(json) else { return nil }; return { podcasts.tab_ = v }
            case "lists": guard let v: [Item] = Bridge.read(json) else { return nil }; return { podcasts.lists_ = v }
            case "shows": guard let v: [Item] = Bridge.read(json) else { return nil }; return { podcasts.shows_ = v }
            case "channels": guard let v: [Item] = Bridge.read(json) else { return nil }; return { podcasts.channels_ = v }
            case "going": guard let v: [Episode] = Bridge.read(json) else { return nil }; return { podcasts.going_ = v }
            case "kept": guard let v: [Episode] = Bridge.read(json) else { return nil }; return { podcasts.kept_ = v }
            case "found": guard let v: [Episode] = Bridge.read(json) else { return nil }; return { podcasts.found_ = v }
            case "kept-sort": guard let v: Int = Bridge.read(json) else { return nil }; return { podcasts.keptSort_ = v }
            case "kept-down": guard let v: Bool = Bridge.read(json) else { return nil }; return { podcasts.keptDown_ = v }
            case "kept-query": guard let v: String = Bridge.read(json) else { return nil }; return { podcasts.keptQuery_ = v }
            case "author": guard let v: String = Bridge.read(json) else { return nil }; return { podcasts.author_ = v }
            case "has-author": guard let v: Bool = Bridge.read(json) else { return nil }; return { podcasts.hasAuthor_ = v }
            case "about": guard let v: String = Bridge.read(json) else { return nil }; return { podcasts.about_ = v }
            case "episodes": guard let v: [Episode] = Bridge.read(json) else { return nil }; return { podcasts.episodes_ = v }
            case "loading": guard let v: Bool = Bridge.read(json) else { return nil }; return { podcasts.loading_ = v }
            case "more": guard let v: Bool = Bridge.read(json) else { return nil }; return { podcasts.more_ = v }
            case "error": guard let v: String = Bridge.read(json) else { return nil }; return { podcasts.error_ = v }
            case "query": guard let v: String = Bridge.read(json) else { return nil }; return { podcasts.query_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Poster {
        fileprivate var preview_: Picture = Picture()
        var preview: Picture { get { preview_ } set { preview_ = newValue; Bridge.set("Poster.preview", newValue) } }
        fileprivate var busy_: Bool = false
        var busy: Bool { get { busy_ } set { busy_ = newValue; Bridge.set("Poster.busy", newValue) } }
        fileprivate var style_: PosterStyle = PosterStyle()
        var style: PosterStyle { get { style_ } set { style_ = newValue; Bridge.set("Poster.style", newValue) } }
        fileprivate var moving_: Bool = false
        var moving: Bool { get { moving_ } set { moving_ = newValue; Bridge.set("Poster.moving", newValue) } }
        fileprivate var hasVideo_: Bool = false
        var hasVideo: Bool { get { hasVideo_ } set { hasVideo_ = newValue; Bridge.set("Poster.has-video", newValue) } }
        fileprivate var pages_: [PosterFamily] = []
        var pages: [PosterFamily] { get { pages_ } set { pages_ = newValue; Bridge.set("Poster.pages", newValue) } }
        fileprivate var films_: [PosterFamily] = []
        var films: [PosterFamily] { get { films_ } set { films_ = newValue; Bridge.set("Poster.films", newValue) } }
        fileprivate var kind_: PosterKind = PosterKind()
        var kind: PosterKind { get { kind_ } set { kind_ = newValue; Bridge.set("Poster.kind", newValue) } }
        fileprivate var verses_: [String] = []
        var verses: [String] { get { verses_ } set { verses_ = newValue; Bridge.set("Poster.verses", newValue) } }
        fileprivate var finding_: Bool = false
        var finding: Bool { get { finding_ } set { finding_ = newValue; Bridge.set("Poster.finding", newValue) } }
        fileprivate var from_: Int = 0
        var from: Int { get { from_ } set { from_ = newValue; Bridge.set("Poster.from", newValue) } }
        fileprivate var count_: Int = 0
        var count: Int { get { count_ } set { count_ = newValue; Bridge.set("Poster.count", newValue) } }
        fileprivate var only_: Bool = false
        var only: Bool { get { only_ } set { only_ = newValue; Bridge.set("Poster.only", newValue) } }
        fileprivate var fit_: Bool = false
        var fit: Bool { get { fit_ } set { fit_ = newValue; Bridge.set("Poster.fit", newValue) } }
        fileprivate var effects_: [String] = []
        var effects: [String] { get { effects_ } set { effects_ = newValue; Bridge.set("Poster.effects", newValue) } }
        fileprivate var pieces_: [String] = []
        var pieces: [String] { get { pieces_ } set { pieces_ = newValue; Bridge.set("Poster.pieces", newValue) } }
        fileprivate var held_: Int = 0
        var held: Int { get { held_ } set { held_ = newValue; Bridge.set("Poster.held", newValue) } }
        fileprivate var heldX_: Double = 0.0
        var heldX: Double { get { heldX_ } set { heldX_ = newValue; Bridge.set("Poster.held-x", newValue) } }
        fileprivate var heldY_: Double = 0.0
        var heldY: Double { get { heldY_ } set { heldY_ = newValue; Bridge.set("Poster.held-y", newValue) } }
        fileprivate var heldW_: Double = 0.0
        var heldW: Double { get { heldW_ } set { heldW_ = newValue; Bridge.set("Poster.held-w", newValue) } }
        fileprivate var heldH_: Double = 0.0
        var heldH: Double { get { heldH_ } set { heldH_ = newValue; Bridge.set("Poster.held-h", newValue) } }
        fileprivate var heldSize_: Double = 0.0
        var heldSize: Double { get { heldSize_ } set { heldSize_ = newValue; Bridge.set("Poster.held-size", newValue) } }
        fileprivate var heldFrom_: Double = 0.0
        var heldFrom: Double { get { heldFrom_ } set { heldFrom_ = newValue; Bridge.set("Poster.held-from", newValue) } }
        fileprivate var heldTo_: Double = 0.0
        var heldTo: Double { get { heldTo_ } set { heldTo_ = newValue; Bridge.set("Poster.held-to", newValue) } }
        fileprivate var middleX_: Bool = false
        var middleX: Bool { get { middleX_ } set { middleX_ = newValue; Bridge.set("Poster.middle-x", newValue) } }
        fileprivate var middleY_: Bool = false
        var middleY: Bool { get { middleY_ } set { middleY_ = newValue; Bridge.set("Poster.middle-y", newValue) } }
        fileprivate var note_: String = ""
        var note: String { get { note_ } set { note_ = newValue; Bridge.set("Poster.note", newValue) } }
        fileprivate var formats_: [String] = []
        var formats: [String] { get { formats_ } set { formats_ = newValue; Bridge.set("Poster.formats", newValue) } }
        fileprivate var backs_: [String] = []
        var backs: [String] { get { backs_ } set { backs_ = newValue; Bridge.set("Poster.backs", newValue) } }
        fileprivate var filmBacks_: [String] = []
        var filmBacks: [String] { get { filmBacks_ } set { filmBacks_ = newValue; Bridge.set("Poster.film-backs", newValue) } }
        fileprivate var moods_: [String] = []
        var moods: [String] { get { moods_ } set { moods_ = newValue; Bridge.set("Poster.moods", newValue) } }
        fileprivate var fonts_: [String] = []
        var fonts: [String] { get { fonts_ } set { fonts_ = newValue; Bridge.set("Poster.fonts", newValue) } }
        fileprivate var places_: [String] = []
        var places: [String] { get { places_ } set { places_ = newValue; Bridge.set("Poster.places", newValue) } }
        fileprivate var icons_: [Picture] = []
        var icons: [Picture] { get { icons_ } set { icons_ = newValue; Bridge.set("Poster.icons", newValue) } }
        fileprivate var seeds_: [Swatch] = []
        var seeds: [Swatch] { get { seeds_ } set { seeds_ = newValue; Bridge.set("Poster.seeds", newValue) } }
        fileprivate var swatches_: [Swatch] = []
        var swatches: [Swatch] { get { swatches_ } set { swatches_ = newValue; Bridge.set("Poster.swatches", newValue) } }
        fileprivate var start_: Double = 0.0
        var start: Double { get { start_ } set { start_ = newValue; Bridge.set("Poster.start", newValue) } }
        fileprivate var length_: Double = 0.0
        var length: Double { get { length_ } set { length_ = newValue; Bridge.set("Poster.length", newValue) } }
        fileprivate var here_: Bool = false
        var here: Bool { get { here_ } set { here_ = newValue; Bridge.set("Poster.here", newValue) } }
        fileprivate var making_: Bool = false
        var making: Bool { get { making_ } set { making_ = newValue; Bridge.set("Poster.making", newValue) } }
        fileprivate var part_: Double = 0.0
        var part: Double { get { part_ } set { part_ = newValue; Bridge.set("Poster.part", newValue) } }
        fileprivate var fixed_: Bool = false
        var fixed: Bool { get { fixed_ } set { fixed_ = newValue; Bridge.set("Poster.fixed", newValue) } }
        fileprivate var address_: String = ""
        var address: String { get { address_ } set { address_ = newValue; Bridge.set("Poster.address", newValue) } }
        fileprivate var code_: Picture = Picture()
        var code: Picture { get { code_ } set { code_ = newValue; Bridge.set("Poster.code", newValue) } }
        fileprivate var phone_: String = ""
        var phone: String { get { phone_ } set { phone_ = newValue; Bridge.set("Poster.phone", newValue) } }
        fileprivate var group_: Int = 0
        var group: Int { get { group_ } set { group_ = newValue; Bridge.set("Poster.group", newValue) } }
        fileprivate var sending_: Bool = false
        var sending: Bool { get { sending_ } set { sending_ = newValue; Bridge.set("Poster.sending", newValue) } }
        func hold(_ v0: Int) { Bridge.call("Poster.hold", [v0]) }
        func grab(_ v0: Double, _ v1: Double) { Bridge.call("Poster.grab", [v0, v1]) }
        func pull(_ v0: Double, _ v1: Double) { Bridge.call("Poster.pull", [v0, v1]) }
        func drop() { Bridge.call("Poster.drop", []) }
        func put(_ v0: Double, _ v1: Double) { Bridge.call("Poster.put", [v0, v1]) }
        func resize(_ v0: Double) { Bridge.call("Poster.resize", [v0]) }
        func putBack(_ v0: Bool) { Bridge.call("Poster.put-back", [v0]) }
        func openWords() { Bridge.call("Poster.open-words", []) }
        func changed() { Bridge.call("Poster.changed", []) }
        func fromHere() { Bridge.call("Poster.from-here", []) }
        func save() { Bridge.call("Poster.save", []) }
        func stop() { Bridge.call("Poster.stop", []) }
        func copyImage() { Bridge.call("Poster.copy-image", []) }
        func copyText() { Bridge.call("Poster.copy-text", []) }
        func copyLink() { Bridge.call("Poster.copy-link", []) }
        func send(_ v0: Int) { Bridge.call("Poster.send", [v0]) }
        func toPhone() { Bridge.call("Poster.to-phone", []) }
        func story() { Bridge.call("Poster.story", []) }
        func closed() { Bridge.call("Poster.closed", []) }
        func ratio() async -> Double { await Bridge.ask("Poster.ratio", [], or: 0.0) }
        func clock(_ v0: Double) async -> String { await Bridge.ask("Poster.clock", [v0], or: "") }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "preview": guard let v: Picture = Bridge.read(json) else { return nil }; return { poster.preview_ = v }
            case "busy": guard let v: Bool = Bridge.read(json) else { return nil }; return { poster.busy_ = v }
            case "style": guard let v: PosterStyle = Bridge.read(json) else { return nil }; return { poster.style_ = v }
            case "moving": guard let v: Bool = Bridge.read(json) else { return nil }; return { poster.moving_ = v }
            case "has-video": guard let v: Bool = Bridge.read(json) else { return nil }; return { poster.hasVideo_ = v }
            case "pages": guard let v: [PosterFamily] = Bridge.read(json) else { return nil }; return { poster.pages_ = v }
            case "films": guard let v: [PosterFamily] = Bridge.read(json) else { return nil }; return { poster.films_ = v }
            case "kind": guard let v: PosterKind = Bridge.read(json) else { return nil }; return { poster.kind_ = v }
            case "verses": guard let v: [String] = Bridge.read(json) else { return nil }; return { poster.verses_ = v }
            case "finding": guard let v: Bool = Bridge.read(json) else { return nil }; return { poster.finding_ = v }
            case "from": guard let v: Int = Bridge.read(json) else { return nil }; return { poster.from_ = v }
            case "count": guard let v: Int = Bridge.read(json) else { return nil }; return { poster.count_ = v }
            case "only": guard let v: Bool = Bridge.read(json) else { return nil }; return { poster.only_ = v }
            case "fit": guard let v: Bool = Bridge.read(json) else { return nil }; return { poster.fit_ = v }
            case "effects": guard let v: [String] = Bridge.read(json) else { return nil }; return { poster.effects_ = v }
            case "pieces": guard let v: [String] = Bridge.read(json) else { return nil }; return { poster.pieces_ = v }
            case "held": guard let v: Int = Bridge.read(json) else { return nil }; return { poster.held_ = v }
            case "held-x": guard let v: Double = Bridge.read(json) else { return nil }; return { poster.heldX_ = v }
            case "held-y": guard let v: Double = Bridge.read(json) else { return nil }; return { poster.heldY_ = v }
            case "held-w": guard let v: Double = Bridge.read(json) else { return nil }; return { poster.heldW_ = v }
            case "held-h": guard let v: Double = Bridge.read(json) else { return nil }; return { poster.heldH_ = v }
            case "held-size": guard let v: Double = Bridge.read(json) else { return nil }; return { poster.heldSize_ = v }
            case "held-from": guard let v: Double = Bridge.read(json) else { return nil }; return { poster.heldFrom_ = v }
            case "held-to": guard let v: Double = Bridge.read(json) else { return nil }; return { poster.heldTo_ = v }
            case "middle-x": guard let v: Bool = Bridge.read(json) else { return nil }; return { poster.middleX_ = v }
            case "middle-y": guard let v: Bool = Bridge.read(json) else { return nil }; return { poster.middleY_ = v }
            case "note": guard let v: String = Bridge.read(json) else { return nil }; return { poster.note_ = v }
            case "formats": guard let v: [String] = Bridge.read(json) else { return nil }; return { poster.formats_ = v }
            case "backs": guard let v: [String] = Bridge.read(json) else { return nil }; return { poster.backs_ = v }
            case "film-backs": guard let v: [String] = Bridge.read(json) else { return nil }; return { poster.filmBacks_ = v }
            case "moods": guard let v: [String] = Bridge.read(json) else { return nil }; return { poster.moods_ = v }
            case "fonts": guard let v: [String] = Bridge.read(json) else { return nil }; return { poster.fonts_ = v }
            case "places": guard let v: [String] = Bridge.read(json) else { return nil }; return { poster.places_ = v }
            case "icons": guard let v: [Picture] = Bridge.read(json) else { return nil }; return { poster.icons_ = v }
            case "seeds": guard let v: [Swatch] = Bridge.read(json) else { return nil }; return { poster.seeds_ = v }
            case "swatches": guard let v: [Swatch] = Bridge.read(json) else { return nil }; return { poster.swatches_ = v }
            case "start": guard let v: Double = Bridge.read(json) else { return nil }; return { poster.start_ = v }
            case "length": guard let v: Double = Bridge.read(json) else { return nil }; return { poster.length_ = v }
            case "here": guard let v: Bool = Bridge.read(json) else { return nil }; return { poster.here_ = v }
            case "making": guard let v: Bool = Bridge.read(json) else { return nil }; return { poster.making_ = v }
            case "part": guard let v: Double = Bridge.read(json) else { return nil }; return { poster.part_ = v }
            case "fixed": guard let v: Bool = Bridge.read(json) else { return nil }; return { poster.fixed_ = v }
            case "address": guard let v: String = Bridge.read(json) else { return nil }; return { poster.address_ = v }
            case "code": guard let v: Picture = Bridge.read(json) else { return nil }; return { poster.code_ = v }
            case "phone": guard let v: String = Bridge.read(json) else { return nil }; return { poster.phone_ = v }
            case "group": guard let v: Int = Bridge.read(json) else { return nil }; return { poster.group_ = v }
            case "sending": guard let v: Bool = Bridge.read(json) else { return nil }; return { poster.sending_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Prefs {
        fileprivate var open_: Bool = false
        var open: Bool { get { open_ } set { open_ = newValue; Bridge.set("Prefs.open", newValue) } }
        fileprivate var services_: Bool = false
        var services: Bool { get { services_ } set { services_ = newValue; Bridge.set("Prefs.services", newValue) } }
        fileprivate var root_: [SettingGroup] = []
        var root: [SettingGroup] { get { root_ } set { root_ = newValue; Bridge.set("Prefs.root", newValue) } }
        fileprivate var page_: String = ""
        var page: String { get { page_ } set { page_ = newValue; Bridge.set("Prefs.page", newValue) } }
        fileprivate var title_: String = ""
        var title: String { get { title_ } set { title_ = newValue; Bridge.set("Prefs.title", newValue) } }
        fileprivate var nested_: Bool = false
        var nested: Bool { get { nested_ } set { nested_ = newValue; Bridge.set("Prefs.nested", newValue) } }
        fileprivate var groups_: [SettingGroup] = []
        var groups: [SettingGroup] { get { groups_ } set { groups_ = newValue; Bridge.set("Prefs.groups", newValue) } }
        fileprivate var turns_: Int = 0
        var turns: Int { get { turns_ } set { turns_ = newValue; Bridge.set("Prefs.turns", newValue) } }
        fileprivate var way_: Int = 0
        var way: Int { get { way_ } set { way_ = newValue; Bridge.set("Prefs.way", newValue) } }
        fileprivate var oldPage_: String = ""
        var oldPage: String { get { oldPage_ } set { oldPage_ = newValue; Bridge.set("Prefs.old-page", newValue) } }
        fileprivate var oldTitle_: String = ""
        var oldTitle: String { get { oldTitle_ } set { oldTitle_ = newValue; Bridge.set("Prefs.old-title", newValue) } }
        fileprivate var oldGroups_: [SettingGroup] = []
        var oldGroups: [SettingGroup] { get { oldGroups_ } set { oldGroups_ = newValue; Bridge.set("Prefs.old-groups", newValue) } }
        fileprivate var oldY_: Double = 0.0
        var oldY: Double { get { oldY_ } set { oldY_ = newValue; Bridge.set("Prefs.old-y", newValue) } }
        fileprivate var scrolled_: Double = 0.0
        var scrolled: Double { get { scrolled_ } set { scrolled_ = newValue; Bridge.set("Prefs.scrolled", newValue) } }
        fileprivate var starts_: Double = 0.0
        var starts: Double { get { starts_ } set { starts_ = newValue; Bridge.set("Prefs.starts", newValue) } }
        fileprivate var query_: String = ""
        var query: String { get { query_ } set { query_ = newValue; Bridge.set("Prefs.query", newValue) } }
        fileprivate var opened_: String = ""
        var opened: String { get { opened_ } set { opened_ = newValue; Bridge.set("Prefs.opened", newValue) } }
        fileprivate var asking_: String = ""
        var asking: String { get { asking_ } set { asking_ = newValue; Bridge.set("Prefs.asking", newValue) } }
        fileprivate var found_: [SettingGroup] = []
        var found: [SettingGroup] { get { found_ } set { found_ = newValue; Bridge.set("Prefs.found", newValue) } }
        fileprivate var pickedSpot_: String = ""
        var pickedSpot: String { get { pickedSpot_ } set { pickedSpot_ = newValue; Bridge.set("Prefs.picked-spot", newValue) } }
        fileprivate var marked_: String = ""
        var marked: String { get { marked_ } set { marked_ = newValue; Bridge.set("Prefs.marked", newValue) } }
        fileprivate var markedY_: Double = 0.0
        var markedY: Double { get { markedY_ } set { markedY_ = newValue; Bridge.set("Prefs.marked-y", newValue) } }
        fileprivate var marks_: Int = 0
        var marks: Int { get { marks_ } set { marks_ = newValue; Bridge.set("Prefs.marks", newValue) } }
        fileprivate(set) var appIcons: [Picture] = []
        fileprivate(set) var icons: [Picture] = []
        func find(_ v0: String) { Bridge.call("Prefs.find", [v0]) }
        func show(_ v0: String) { Bridge.call("Prefs.show", [v0]) }
        func back() { Bridge.call("Prefs.back", []) }
        func close() { Bridge.call("Prefs.close", []) }
        func search(_ v0: String) { Bridge.call("Prefs.search", [v0]) }
        func toggled(_ v0: String, _ v1: Bool) { Bridge.call("Prefs.toggled", [v0, v1]) }
        func picked(_ v0: String, _ v1: Int) { Bridge.call("Prefs.picked", [v0, v1]) }
        func moved(_ v0: String, _ v1: Double) { Bridge.call("Prefs.moved", [v0, v1]) }
        func pressed(_ v0: String) { Bridge.call("Prefs.pressed", [v0]) }
        func typed(_ v0: String, _ v1: String) { Bridge.call("Prefs.typed", [v0, v1]) }
        func shifted(_ v0: String, _ v1: Int) { Bridge.call("Prefs.shifted", [v0, v1]) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "open": guard let v: Bool = Bridge.read(json) else { return nil }; return { prefs.open_ = v }
            case "services": guard let v: Bool = Bridge.read(json) else { return nil }; return { prefs.services_ = v }
            case "root": guard let v: [SettingGroup] = Bridge.read(json) else { return nil }; return { prefs.root_ = v }
            case "page": guard let v: String = Bridge.read(json) else { return nil }; return { prefs.page_ = v }
            case "title": guard let v: String = Bridge.read(json) else { return nil }; return { prefs.title_ = v }
            case "nested": guard let v: Bool = Bridge.read(json) else { return nil }; return { prefs.nested_ = v }
            case "groups": guard let v: [SettingGroup] = Bridge.read(json) else { return nil }; return { prefs.groups_ = v }
            case "turns": guard let v: Int = Bridge.read(json) else { return nil }; return { prefs.turns_ = v }
            case "way": guard let v: Int = Bridge.read(json) else { return nil }; return { prefs.way_ = v }
            case "old-page": guard let v: String = Bridge.read(json) else { return nil }; return { prefs.oldPage_ = v }
            case "old-title": guard let v: String = Bridge.read(json) else { return nil }; return { prefs.oldTitle_ = v }
            case "old-groups": guard let v: [SettingGroup] = Bridge.read(json) else { return nil }; return { prefs.oldGroups_ = v }
            case "old-y": guard let v: Double = Bridge.read(json) else { return nil }; return { prefs.oldY_ = v }
            case "scrolled": guard let v: Double = Bridge.read(json) else { return nil }; return { prefs.scrolled_ = v }
            case "starts": guard let v: Double = Bridge.read(json) else { return nil }; return { prefs.starts_ = v }
            case "query": guard let v: String = Bridge.read(json) else { return nil }; return { prefs.query_ = v }
            case "opened": guard let v: String = Bridge.read(json) else { return nil }; return { prefs.opened_ = v }
            case "asking": guard let v: String = Bridge.read(json) else { return nil }; return { prefs.asking_ = v }
            case "found": guard let v: [SettingGroup] = Bridge.read(json) else { return nil }; return { prefs.found_ = v }
            case "picked-spot": guard let v: String = Bridge.read(json) else { return nil }; return { prefs.pickedSpot_ = v }
            case "marked": guard let v: String = Bridge.read(json) else { return nil }; return { prefs.marked_ = v }
            case "marked-y": guard let v: Double = Bridge.read(json) else { return nil }; return { prefs.markedY_ = v }
            case "marks": guard let v: Int = Bridge.read(json) else { return nil }; return { prefs.marks_ = v }
            case "app-icons": guard let v: [Picture] = Bridge.read(json) else { return nil }; return { prefs.appIcons = v }
            case "icons": guard let v: [Picture] = Bridge.read(json) else { return nil }; return { prefs.icons = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Presence {
        fileprivate var signed_: Bool = false
        var signed: Bool { get { signed_ } set { signed_ = newValue; Bridge.set("Presence.signed", newValue) } }
        fileprivate var name_: String = ""
        var name: String { get { name_ } set { name_ = newValue; Bridge.set("Presence.name", newValue) } }
        fileprivate var note_: String = ""
        var note: String { get { note_ } set { note_ = newValue; Bridge.set("Presence.note", newValue) } }
        fileprivate var photo_: Picture = Picture()
        var photo: Picture { get { photo_ } set { photo_ = newValue; Bridge.set("Presence.photo", newValue) } }
        fileprivate var error_: String = ""
        var error: String { get { error_ } set { error_ = newValue; Bridge.set("Presence.error", newValue) } }
        fileprivate var busy_: Bool = false
        var busy: Bool { get { busy_ } set { busy_ = newValue; Bridge.set("Presence.busy", newValue) } }
        fileprivate var verb_: String = ""
        var verb: String { get { verb_ } set { verb_ = newValue; Bridge.set("Presence.verb", newValue) } }
        fileprivate var title_: String = ""
        var title: String { get { title_ } set { title_ = newValue; Bridge.set("Presence.title", newValue) } }
        fileprivate var details_: String = ""
        var details: String { get { details_ } set { details_ = newValue; Bridge.set("Presence.details", newValue) } }
        fileprivate var state_: String = ""
        var state: String { get { state_ } set { state_ = newValue; Bridge.set("Presence.state", newValue) } }
        fileprivate var album_: String = ""
        var album: String { get { album_ } set { album_ = newValue; Bridge.set("Presence.album", newValue) } }
        fileprivate var buttons_: [String] = []
        var buttons: [String] { get { buttons_ } set { buttons_ = newValue; Bridge.set("Presence.buttons", newValue) } }
        fileprivate var song_: Bool = false
        var song: Bool { get { song_ } set { song_ = newValue; Bridge.set("Presence.song", newValue) } }
        fileprivate var editing_: Bool = false
        var editing: Bool { get { editing_ } set { editing_ = newValue; Bridge.set("Presence.editing", newValue) } }
        fileprivate var target_: String = ""
        var target: String { get { target_ } set { target_ = newValue; Bridge.set("Presence.target", newValue) } }
        func login() { Bridge.call("Presence.login", []) }
        func logout() { Bridge.call("Presence.logout", []) }
        func edit(_ v0: Bool) { Bridge.call("Presence.edit", [v0]) }
        func template(_ v0: String) async -> String { await Bridge.ask("Presence.template", [v0], or: "") }
        func save(_ v0: String, _ v1: String) { Bridge.call("Presence.save", [v0, v1]) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "signed": guard let v: Bool = Bridge.read(json) else { return nil }; return { presence.signed_ = v }
            case "name": guard let v: String = Bridge.read(json) else { return nil }; return { presence.name_ = v }
            case "note": guard let v: String = Bridge.read(json) else { return nil }; return { presence.note_ = v }
            case "photo": guard let v: Picture = Bridge.read(json) else { return nil }; return { presence.photo_ = v }
            case "error": guard let v: String = Bridge.read(json) else { return nil }; return { presence.error_ = v }
            case "busy": guard let v: Bool = Bridge.read(json) else { return nil }; return { presence.busy_ = v }
            case "verb": guard let v: String = Bridge.read(json) else { return nil }; return { presence.verb_ = v }
            case "title": guard let v: String = Bridge.read(json) else { return nil }; return { presence.title_ = v }
            case "details": guard let v: String = Bridge.read(json) else { return nil }; return { presence.details_ = v }
            case "state": guard let v: String = Bridge.read(json) else { return nil }; return { presence.state_ = v }
            case "album": guard let v: String = Bridge.read(json) else { return nil }; return { presence.album_ = v }
            case "buttons": guard let v: [String] = Bridge.read(json) else { return nil }; return { presence.buttons_ = v }
            case "song": guard let v: Bool = Bridge.read(json) else { return nil }; return { presence.song_ = v }
            case "editing": guard let v: Bool = Bridge.read(json) else { return nil }; return { presence.editing_ = v }
            case "target": guard let v: String = Bridge.read(json) else { return nil }; return { presence.target_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Present {
        fileprivate var film_: Bool = false
        var film: Bool { get { film_ } set { film_ = newValue; Bridge.set("Present.film", newValue) } }
        fileprivate var from_: String = ""
        var from: String { get { from_ } set { from_ = newValue; Bridge.set("Present.from", newValue) } }
        fileprivate var busy_: Bool = false
        var busy: Bool { get { busy_ } set { busy_ = newValue; Bridge.set("Present.busy", newValue) } }
        fileprivate var part_: Double = 0.0
        var part: Double { get { part_ } set { part_ = newValue; Bridge.set("Present.part", newValue) } }
        fileprivate var error_: String = ""
        var error: String { get { error_ } set { error_ = newValue; Bridge.set("Present.error", newValue) } }
        func take(_ v0: Bool) { Bridge.call("Present.take", [v0]) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "film": guard let v: Bool = Bridge.read(json) else { return nil }; return { present.film_ = v }
            case "from": guard let v: String = Bridge.read(json) else { return nil }; return { present.from_ = v }
            case "busy": guard let v: Bool = Bridge.read(json) else { return nil }; return { present.busy_ = v }
            case "part": guard let v: Double = Bridge.read(json) else { return nil }; return { present.part_ = v }
            case "error": guard let v: String = Bridge.read(json) else { return nil }; return { present.error_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Recap {
        fileprivate var year_: Int = 0
        var year: Int { get { year_ } set { year_ = newValue; Bridge.set("Recap.year", newValue) } }
        fileprivate var invited_: Bool = false
        var invited: Bool { get { invited_ } set { invited_ = newValue; Bridge.set("Recap.invited", newValue) } }
        fileprivate var covers_: [Song] = []
        var covers: [Song] { get { covers_ } set { covers_ = newValue; Bridge.set("Recap.covers", newValue) } }
        fileprivate var teaser_: String = ""
        var teaser: String { get { teaser_ } set { teaser_ = newValue; Bridge.set("Recap.teaser", newValue) } }
        fileprivate var loading_: Bool = false
        var loading: Bool { get { loading_ } set { loading_ = newValue; Bridge.set("Recap.loading", newValue) } }
        fileprivate var open_: Bool = false
        var open: Bool { get { open_ } set { open_ = newValue; Bridge.set("Recap.open", newValue) } }
        fileprivate var whole_: Bool = false
        var whole: Bool { get { whole_ } set { whole_ = newValue; Bridge.set("Recap.whole", newValue) } }
        fileprivate var at_: Int = 0
        var at: Int { get { at_ } set { at_ = newValue; Bridge.set("Recap.at", newValue) } }
        fileprivate var count_: Int = 0
        var count: Int { get { count_ } set { count_ = newValue; Bridge.set("Recap.count", newValue) } }
        fileprivate var progress_: Double = 0.0
        var progress: Double { get { progress_ } set { progress_ = newValue; Bridge.set("Recap.progress", newValue) } }
        fileprivate var scene_: Picture = Picture()
        var scene: Picture { get { scene_ } set { scene_ = newValue; Bridge.set("Recap.scene", newValue) } }
        fileprivate var lines_: [StoryLine] = []
        var lines: [StoryLine] { get { lines_ } set { lines_ = newValue; Bridge.set("Recap.lines", newValue) } }
        fileprivate var spoken_: String = ""
        var spoken: String { get { spoken_ } set { spoken_ = newValue; Bridge.set("Recap.spoken", newValue) } }
        fileprivate var ink_: UInt32 = 0
        var ink: UInt32 { get { ink_ } set { ink_ = newValue; Bridge.set("Recap.ink", newValue) } }
        fileprivate var paper_: UInt32 = 0
        var paper: UInt32 { get { paper_ } set { paper_ = newValue; Bridge.set("Recap.paper", newValue) } }
        fileprivate var onPaper_: UInt32 = 0
        var onPaper: UInt32 { get { onPaper_ } set { onPaper_ = newValue; Bridge.set("Recap.on-paper", newValue) } }
        fileprivate var asking_: Bool = false
        var asking: Bool { get { asking_ } set { asking_ = newValue; Bridge.set("Recap.asking", newValue) } }
        fileprivate var twirl_: Bool = false
        var twirl: Bool { get { twirl_ } set { twirl_ = newValue; Bridge.set("Recap.twirl", newValue) } }
        fileprivate var music_: Bool = false
        var music: Bool { get { music_ } set { music_ = newValue; Bridge.set("Recap.music", newValue) } }
        func start() { Bridge.call("Recap.start", []) }
        func dismiss() { Bridge.call("Recap.dismiss", []) }
        func turned() { Bridge.call("Recap.turned", []) }
        func room(_ v0: Double, _ v1: Double, _ v2: Double, _ v3: Double) { Bridge.call("Recap.room", [v0, v1, v2, v3]) }
        func tap(_ v0: Double, _ v1: Double) { Bridge.call("Recap.tap", [v0, v1]) }
        func hold(_ v0: Bool) { Bridge.call("Recap.hold", [v0]) }
        func step(_ v0: Int) { Bridge.call("Recap.step", [v0]) }
        func pick(_ v0: Int) { Bridge.call("Recap.pick", [v0]) }
        func drag(_ v0: Double, _ v1: Double, _ v2: Double) { Bridge.call("Recap.drag", [v0, v1, v2]) }
        func release() { Bridge.call("Recap.release", []) }
        func share() { Bridge.call("Recap.share", []) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "year": guard let v: Int = Bridge.read(json) else { return nil }; return { recap.year_ = v }
            case "invited": guard let v: Bool = Bridge.read(json) else { return nil }; return { recap.invited_ = v }
            case "covers": guard let v: [Song] = Bridge.read(json) else { return nil }; return { recap.covers_ = v }
            case "teaser": guard let v: String = Bridge.read(json) else { return nil }; return { recap.teaser_ = v }
            case "loading": guard let v: Bool = Bridge.read(json) else { return nil }; return { recap.loading_ = v }
            case "open": guard let v: Bool = Bridge.read(json) else { return nil }; return { recap.open_ = v }
            case "whole": guard let v: Bool = Bridge.read(json) else { return nil }; return { recap.whole_ = v }
            case "at": guard let v: Int = Bridge.read(json) else { return nil }; return { recap.at_ = v }
            case "count": guard let v: Int = Bridge.read(json) else { return nil }; return { recap.count_ = v }
            case "progress": guard let v: Double = Bridge.read(json) else { return nil }; return { recap.progress_ = v }
            case "scene": guard let v: Picture = Bridge.read(json) else { return nil }; return { recap.scene_ = v }
            case "lines": guard let v: [StoryLine] = Bridge.read(json) else { return nil }; return { recap.lines_ = v }
            case "spoken": guard let v: String = Bridge.read(json) else { return nil }; return { recap.spoken_ = v }
            case "ink": guard let v: UInt32 = Bridge.read(json) else { return nil }; return { recap.ink_ = v }
            case "paper": guard let v: UInt32 = Bridge.read(json) else { return nil }; return { recap.paper_ = v }
            case "on-paper": guard let v: UInt32 = Bridge.read(json) else { return nil }; return { recap.onPaper_ = v }
            case "asking": guard let v: Bool = Bridge.read(json) else { return nil }; return { recap.asking_ = v }
            case "twirl": guard let v: Bool = Bridge.read(json) else { return nil }; return { recap.twirl_ = v }
            case "music": guard let v: Bool = Bridge.read(json) else { return nil }; return { recap.music_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Restoring {
        fileprivate var copies_: [BackupCopy] = []
        var copies: [BackupCopy] { get { copies_ } set { copies_ = newValue; Bridge.set("Restoring.copies", newValue) } }
        fileprivate var picking_: Bool = false
        var picking: Bool { get { picking_ } set { picking_ = newValue; Bridge.set("Restoring.picking", newValue) } }
        fileprivate var busy_: Bool = false
        var busy: Bool { get { busy_ } set { busy_ = newValue; Bridge.set("Restoring.busy", newValue) } }
        fileprivate var searching_: Bool = false
        var searching: Bool { get { searching_ } set { searching_ = newValue; Bridge.set("Restoring.searching", newValue) } }
        fileprivate var looked_: Bool = false
        var looked: Bool { get { looked_ } set { looked_ = newValue; Bridge.set("Restoring.looked", newValue) } }
        func search() { Bridge.call("Restoring.search", []) }
        func folder() { Bridge.call("Restoring.folder", []) }
        func open(_ v0: Int) { Bridge.call("Restoring.open", [v0]) }
        func other() { Bridge.call("Restoring.other", []) }
        func choose(_ v0: Bool) { Bridge.call("Restoring.choose", [v0]) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "copies": guard let v: [BackupCopy] = Bridge.read(json) else { return nil }; return { restoring.copies_ = v }
            case "picking": guard let v: Bool = Bridge.read(json) else { return nil }; return { restoring.picking_ = v }
            case "busy": guard let v: Bool = Bridge.read(json) else { return nil }; return { restoring.busy_ = v }
            case "searching": guard let v: Bool = Bridge.read(json) else { return nil }; return { restoring.searching_ = v }
            case "looked": guard let v: Bool = Bridge.read(json) else { return nil }; return { restoring.looked_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Scan {
        fileprivate var open_: Bool = false
        var open: Bool { get { open_ } set { open_ = newValue; Bridge.set("Scan.open", newValue) } }
        fileprivate var phase_: Int = 0
        var phase: Int { get { phase_ } set { phase_ = newValue; Bridge.set("Scan.phase", newValue) } }
        fileprivate var message_: String = ""
        var message: String { get { message_ } set { message_ = newValue; Bridge.set("Scan.message", newValue) } }
        fileprivate var picture_: Picture = Picture()
        var picture: Picture { get { picture_ } set { picture_ = newValue; Bridge.set("Scan.picture", newValue) } }
        fileprivate var live_: Bool = false
        var live: Bool { get { live_ } set { live_ = newValue; Bridge.set("Scan.live", newValue) } }
        fileprivate var hasTorch_: Bool = false
        var hasTorch: Bool { get { hasTorch_ } set { hasTorch_ = newValue; Bridge.set("Scan.has-torch", newValue) } }
        fileprivate var torch_: Bool = false
        var torch: Bool { get { torch_ } set { torch_ = newValue; Bridge.set("Scan.torch", newValue) } }
        func start() { Bridge.call("Scan.start", []) }
        func choose() { Bridge.call("Scan.choose", []) }
        func light(_ v0: Bool) { Bridge.call("Scan.light", [v0]) }
        func listen() { Bridge.call("Scan.listen", []) }
        func closed() { Bridge.call("Scan.closed", []) }
        func leave() { Bridge.call("Scan.leave", []) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "open": guard let v: Bool = Bridge.read(json) else { return nil }; return { scan.open_ = v }
            case "phase": guard let v: Int = Bridge.read(json) else { return nil }; return { scan.phase_ = v }
            case "message": guard let v: String = Bridge.read(json) else { return nil }; return { scan.message_ = v }
            case "picture": guard let v: Picture = Bridge.read(json) else { return nil }; return { scan.picture_ = v }
            case "live": guard let v: Bool = Bridge.read(json) else { return nil }; return { scan.live_ = v }
            case "has-torch": guard let v: Bool = Bridge.read(json) else { return nil }; return { scan.hasTorch_ = v }
            case "torch": guard let v: Bool = Bridge.read(json) else { return nil }; return { scan.torch_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Show {
        fileprivate var scene_: Picture = Picture()
        var scene: Picture { get { scene_ } set { scene_ = newValue; Bridge.set("Show.scene", newValue) } }
        fileprivate var styles_: [String] = []
        var styles: [String] { get { styles_ } set { styles_ = newValue; Bridge.set("Show.styles", newValue) } }
        fileprivate var palettes_: [String] = []
        var palettes: [String] { get { palettes_ } set { palettes_ = newValue; Bridge.set("Show.palettes", newValue) } }
        fileprivate var core_: Double = 0.0
        var core: Double { get { core_ } set { core_ = newValue; Bridge.set("Show.core", newValue) } }
        fileprivate var style_: Int = 0
        var style: Int { get { style_ } set { style_ = newValue; Bridge.set("Show.style", newValue) } }
        fileprivate var palette_: Int = 0
        var palette: Int { get { palette_ } set { palette_ = newValue; Bridge.set("Show.palette", newValue) } }
        fileprivate var cover_: Bool = false
        var cover: Bool { get { cover_ } set { cover_ = newValue; Bridge.set("Show.cover", newValue) } }
        fileprivate var dust_: Bool = false
        var dust: Bool { get { dust_ } set { dust_ = newValue; Bridge.set("Show.dust", newValue) } }
        fileprivate var power_: Double = 0.0
        var power: Double { get { power_ } set { power_ = newValue; Bridge.set("Show.power", newValue) } }
        fileprivate var full_: Bool = false
        var full: Bool { get { full_ } set { full_ = newValue; Bridge.set("Show.full", newValue) } }
        fileprivate var watched_: Bool = false
        var watched: Bool { get { watched_ } set { watched_ = newValue; Bridge.set("Show.watched", newValue) } }
        func room(_ v0: Double, _ v1: Double) { Bridge.call("Show.room", [v0, v1]) }
        func changedLook() { Bridge.call("Show.changed-look", []) }
        func setFull(_ v0: Bool) { Bridge.call("Show.set-full", [v0]) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "scene": guard let v: Picture = Bridge.read(json) else { return nil }; return { show.scene_ = v }
            case "styles": guard let v: [String] = Bridge.read(json) else { return nil }; return { show.styles_ = v }
            case "palettes": guard let v: [String] = Bridge.read(json) else { return nil }; return { show.palettes_ = v }
            case "core": guard let v: Double = Bridge.read(json) else { return nil }; return { show.core_ = v }
            case "style": guard let v: Int = Bridge.read(json) else { return nil }; return { show.style_ = v }
            case "palette": guard let v: Int = Bridge.read(json) else { return nil }; return { show.palette_ = v }
            case "cover": guard let v: Bool = Bridge.read(json) else { return nil }; return { show.cover_ = v }
            case "dust": guard let v: Bool = Bridge.read(json) else { return nil }; return { show.dust_ = v }
            case "power": guard let v: Double = Bridge.read(json) else { return nil }; return { show.power_ = v }
            case "full": guard let v: Bool = Bridge.read(json) else { return nil }; return { show.full_ = v }
            case "watched": guard let v: Bool = Bridge.read(json) else { return nil }; return { show.watched_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Singers {
        fileprivate var benches_: [Bench] = []
        var benches: [Bench] { get { benches_ } set { benches_ = newValue; Bridge.set("Singers.benches", newValue) } }
        fileprivate var widest_: Int = 0
        var widest: Int { get { widest_ } set { widest_ = newValue; Bridge.set("Singers.widest", newValue) } }
        fileprivate var some_: Bool = false
        var some: Bool { get { some_ } set { some_ = newValue; Bridge.set("Singers.some", newValue) } }
        func ask() { Bridge.call("Singers.ask", []) }
        func open(_ v0: String) { Bridge.call("Singers.open", [v0]) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "benches": guard let v: [Bench] = Bridge.read(json) else { return nil }; return { singers.benches_ = v }
            case "widest": guard let v: Int = Bridge.read(json) else { return nil }; return { singers.widest_ = v }
            case "some": guard let v: Bool = Bridge.read(json) else { return nil }; return { singers.some_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Site {
        fileprivate var open_: Bool = false
        var open: Bool { get { open_ } set { open_ = newValue; Bridge.set("Site.open", newValue) } }
        fileprivate var title_: String = ""
        var title: String { get { title_ } set { title_ = newValue; Bridge.set("Site.title", newValue) } }
        fileprivate var place_: String = ""
        var place: String { get { place_ } set { place_ = newValue; Bridge.set("Site.place", newValue) } }
        fileprivate var picture_: Picture = Picture()
        var picture: Picture { get { picture_ } set { picture_ = newValue; Bridge.set("Site.picture", newValue) } }
        fileprivate var ready_: Bool = false
        var ready: Bool { get { ready_ } set { ready_ = newValue; Bridge.set("Site.ready", newValue) } }
        fileprivate var outside_: Bool = false
        var outside: Bool { get { outside_ } set { outside_ = newValue; Bridge.set("Site.outside", newValue) } }
        fileprivate var wide_: Bool = false
        var wide: Bool { get { wide_ } set { wide_ = newValue; Bridge.set("Site.wide", newValue) } }
        func room(_ v0: Double, _ v1: Double) { Bridge.call("Site.room", [v0, v1]) }
        func pointer(_ v0: Int, _ v1: Double, _ v2: Double) { Bridge.call("Site.pointer", [v0, v1, v2]) }
        func wheel(_ v0: Double, _ v1: Double, _ v2: Double, _ v3: Double) { Bridge.call("Site.wheel", [v0, v1, v2, v3]) }
        func key(_ v0: String, _ v1: Int, _ v2: Bool) { Bridge.call("Site.key", [v0, v1, v2]) }
        func paste(_ v0: String) { Bridge.call("Site.paste", [v0]) }
        func back() { Bridge.call("Site.back", []) }
        func reload() { Bridge.call("Site.reload", []) }
        func leave() { Bridge.call("Site.leave", []) }
        func browser() { Bridge.call("Site.browser", []) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "open": guard let v: Bool = Bridge.read(json) else { return nil }; return { site.open_ = v }
            case "title": guard let v: String = Bridge.read(json) else { return nil }; return { site.title_ = v }
            case "place": guard let v: String = Bridge.read(json) else { return nil }; return { site.place_ = v }
            case "picture": guard let v: Picture = Bridge.read(json) else { return nil }; return { site.picture_ = v }
            case "ready": guard let v: Bool = Bridge.read(json) else { return nil }; return { site.ready_ = v }
            case "outside": guard let v: Bool = Bridge.read(json) else { return nil }; return { site.outside_ = v }
            case "wide": guard let v: Bool = Bridge.read(json) else { return nil }; return { site.wide_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Sound {
        fileprivate var levels_: [Double] = []
        var levels: [Double] { get { levels_ } set { levels_ = newValue; Bridge.set("Sound.levels", newValue) } }
        fileprivate var watched_: Bool = false
        var watched: Bool { get { watched_ } set { watched_ = newValue; Bridge.set("Sound.watched", newValue) } }
        fileprivate var visualizer_: Int = 0
        var visualizer: Int { get { visualizer_ } set { visualizer_ = newValue; Bridge.set("Sound.visualizer", newValue) } }
        fileprivate var equalizer_: Bool = false
        var equalizer: Bool { get { equalizer_ } set { equalizer_ = newValue; Bridge.set("Sound.equalizer", newValue) } }
        fileprivate var bands_: [Band] = []
        var bands: [Band] { get { bands_ } set { bands_ = newValue; Bridge.set("Sound.bands", newValue) } }
        fileprivate var preset_: Int = 0
        var preset: Int { get { preset_ } set { preset_ = newValue; Bridge.set("Sound.preset", newValue) } }
        fileprivate var profiles_: [Named] = []
        var profiles: [Named] { get { profiles_ } set { profiles_ = newValue; Bridge.set("Sound.profiles", newValue) } }
        fileprivate var profile_: String = ""
        var profile: String { get { profile_ } set { profile_ = newValue; Bridge.set("Sound.profile", newValue) } }
        fileprivate var edited_: Bool = false
        var edited: Bool { get { edited_ } set { edited_ = newValue; Bridge.set("Sound.edited", newValue) } }
        fileprivate var boost_: Double = 0.0
        var boost: Double { get { boost_ } set { boost_ = newValue; Bridge.set("Sound.boost", newValue) } }
        fileprivate var revision_: Int = 0
        var revision: Int { get { revision_ } set { revision_ = newValue; Bridge.set("Sound.revision", newValue) } }
        fileprivate(set) var span: Double = 0.0
        fileprivate var speed_: Double = 0.0
        var speed: Double { get { speed_ } set { speed_ = newValue; Bridge.set("Sound.speed", newValue) } }
        fileprivate var pitch_: Double = 0.0
        var pitch: Double { get { pitch_ } set { pitch_ = newValue; Bridge.set("Sound.pitch", newValue) } }
        fileprivate var linked_: Bool = false
        var linked: Bool { get { linked_ } set { linked_ = newValue; Bridge.set("Sound.linked", newValue) } }
        fileprivate var sleepLeft_: String = ""
        var sleepLeft: String { get { sleepLeft_ } set { sleepLeft_ = newValue; Bridge.set("Sound.sleep-left", newValue) } }
        fileprivate var sleepMinutes_: Int = 0
        var sleepMinutes: Int { get { sleepMinutes_ } set { sleepMinutes_ = newValue; Bridge.set("Sound.sleep-minutes", newValue) } }
        fileprivate var sleepFade_: Bool = false
        var sleepFade: Bool { get { sleepFade_ } set { sleepFade_ = newValue; Bridge.set("Sound.sleep-fade", newValue) } }
        fileprivate var sleepFinish_: Bool = false
        var sleepFinish: Bool { get { sleepFinish_ } set { sleepFinish_ = newValue; Bridge.set("Sound.sleep-finish", newValue) } }
        func curve(_ v0: Double, _ v1: Double, _ v2: Bool, _ v3: Int) async -> String { await Bridge.ask("Sound.curve", [v0, v1, v2, v3], or: "") }
        func setEqualizer(_ v0: Bool) { Bridge.call("Sound.set-equalizer", [v0]) }
        func choosePreset(_ v0: Int) { Bridge.call("Sound.choose-preset", [v0]) }
        func chooseProfile(_ v0: String) { Bridge.call("Sound.choose-profile", [v0]) }
        func deleteProfile(_ v0: String) { Bridge.call("Sound.delete-profile", [v0]) }
        func saveProfile(_ v0: String) { Bridge.call("Sound.save-profile", [v0]) }
        func moveBand(_ v0: Int, _ v1: Double, _ v2: Double) { Bridge.call("Sound.move-band", [v0, v1, v2]) }
        func addBand() { Bridge.call("Sound.add-band", []) }
        func removeBand(_ v0: Int) { Bridge.call("Sound.remove-band", [v0]) }
        func reset() { Bridge.call("Sound.reset", []) }
        func setBoost(_ v0: Double) { Bridge.call("Sound.set-boost", [v0]) }
        func setSpeed(_ v0: Double) { Bridge.call("Sound.set-speed", [v0]) }
        func setPitch(_ v0: Double) { Bridge.call("Sound.set-pitch", [v0]) }
        func setLinked(_ v0: Bool) { Bridge.call("Sound.set-linked", [v0]) }
        func sleep(_ v0: Int) { Bridge.call("Sound.sleep", [v0]) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "levels": guard let v: [Double] = Bridge.read(json) else { return nil }; return { sound.levels_ = v }
            case "watched": guard let v: Bool = Bridge.read(json) else { return nil }; return { sound.watched_ = v }
            case "visualizer": guard let v: Int = Bridge.read(json) else { return nil }; return { sound.visualizer_ = v }
            case "equalizer": guard let v: Bool = Bridge.read(json) else { return nil }; return { sound.equalizer_ = v }
            case "bands": guard let v: [Band] = Bridge.read(json) else { return nil }; return { sound.bands_ = v }
            case "preset": guard let v: Int = Bridge.read(json) else { return nil }; return { sound.preset_ = v }
            case "profiles": guard let v: [Named] = Bridge.read(json) else { return nil }; return { sound.profiles_ = v }
            case "profile": guard let v: String = Bridge.read(json) else { return nil }; return { sound.profile_ = v }
            case "edited": guard let v: Bool = Bridge.read(json) else { return nil }; return { sound.edited_ = v }
            case "boost": guard let v: Double = Bridge.read(json) else { return nil }; return { sound.boost_ = v }
            case "revision": guard let v: Int = Bridge.read(json) else { return nil }; return { sound.revision_ = v }
            case "span": guard let v: Double = Bridge.read(json) else { return nil }; return { sound.span = v }
            case "speed": guard let v: Double = Bridge.read(json) else { return nil }; return { sound.speed_ = v }
            case "pitch": guard let v: Double = Bridge.read(json) else { return nil }; return { sound.pitch_ = v }
            case "linked": guard let v: Bool = Bridge.read(json) else { return nil }; return { sound.linked_ = v }
            case "sleep-left": guard let v: String = Bridge.read(json) else { return nil }; return { sound.sleepLeft_ = v }
            case "sleep-minutes": guard let v: Int = Bridge.read(json) else { return nil }; return { sound.sleepMinutes_ = v }
            case "sleep-fade": guard let v: Bool = Bridge.read(json) else { return nil }; return { sound.sleepFade_ = v }
            case "sleep-finish": guard let v: Bool = Bridge.read(json) else { return nil }; return { sound.sleepFinish_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Spots {
        fileprivate var groups_: [SpotGroup] = []
        var groups: [SpotGroup] { get { groups_ } set { groups_ = newValue; Bridge.set("Spots.groups", newValue) } }
        fileprivate var icons_: [Spot] = []
        var icons: [Spot] { get { icons_ } set { icons_ = newValue; Bridge.set("Spots.icons", newValue) } }
        func icon(_ v0: String) async -> Picture { await Bridge.ask("Spots.icon", [v0], or: Picture()) }
        func here(_ v0: String) async -> Bool { await Bridge.ask("Spots.here", [v0], or: false) }
        func visit(_ v0: String) { Bridge.call("Spots.visit", [v0]) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "groups": guard let v: [SpotGroup] = Bridge.read(json) else { return nil }; return { spots.groups_ = v }
            case "icons": guard let v: [Spot] = Bridge.read(json) else { return nil }; return { spots.icons_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Start {
        fileprivate var steps_: [SetupStep] = []
        var steps: [SetupStep] { get { steps_ } set { steps_ = newValue; Bridge.set("Start.steps", newValue) } }
        fileprivate var choicesFrom_: Int = 0
        var choicesFrom: Int { get { choicesFrom_ } set { choicesFrom_ = newValue; Bridge.set("Start.choices-from", newValue) } }
        fileprivate var covers_: [Song] = []
        var covers: [Song] { get { covers_ } set { covers_ = newValue; Bridge.set("Start.covers", newValue) } }
        fileprivate var seed_: Int = 0
        var seed: Int { get { seed_ } set { seed_ = newValue; Bridge.set("Start.seed", newValue) } }
        fileprivate var install_: Int = 0
        var install: Int { get { install_ } set { install_ = newValue; Bridge.set("Start.install", newValue) } }
        func paint(_ v0: Int) { Bridge.call("Start.paint", [v0]) }
        func figures(_ v0: String, _ v1: Int) async -> [Pin] { await Bridge.ask("Start.figures", [v0, v1], or: []) }
        func thread(_ v0: Int, _ v1: Double, _ v2: Double, _ v3: Int, _ v4: Double, _ v5: Double, _ v6: Double) async -> String { await Bridge.ask("Start.thread", [v0, v1, v2, v3, v4, v5, v6], or: "") }
        func installHere() { Bridge.call("Start.install-here", []) }
        func leaveThere() { Bridge.call("Start.leave-there", []) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "steps": guard let v: [SetupStep] = Bridge.read(json) else { return nil }; return { start.steps_ = v }
            case "choices-from": guard let v: Int = Bridge.read(json) else { return nil }; return { start.choicesFrom_ = v }
            case "covers": guard let v: [Song] = Bridge.read(json) else { return nil }; return { start.covers_ = v }
            case "seed": guard let v: Int = Bridge.read(json) else { return nil }; return { start.seed_ = v }
            case "install": guard let v: Int = Bridge.read(json) else { return nil }; return { start.install_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Stats {
        fileprivate var period_: Int = 0
        var period: Int { get { period_ } set { period_ = newValue; Bridge.set("Stats.period", newValue) } }
        fileprivate var time_: String = ""
        var time: String { get { time_ } set { time_ = newValue; Bridge.set("Stats.time", newValue) } }
        fileprivate var plays_: String = ""
        var plays: String { get { plays_ } set { plays_ = newValue; Bridge.set("Stats.plays", newValue) } }
        fileprivate var streak_: String = ""
        var streak: String { get { streak_ } set { streak_ = newValue; Bridge.set("Stats.streak", newValue) } }
        fileprivate var favouriteHour_: String = ""
        var favouriteHour: String { get { favouriteHour_ } set { favouriteHour_ = newValue; Bridge.set("Stats.favourite-hour", newValue) } }
        fileprivate var songs_: [Ranked] = []
        var songs: [Ranked] { get { songs_ } set { songs_ = newValue; Bridge.set("Stats.songs", newValue) } }
        fileprivate var artists_: [Ranked] = []
        var artists: [Ranked] { get { artists_ } set { artists_ = newValue; Bridge.set("Stats.artists", newValue) } }
        fileprivate var albums_: [Ranked] = []
        var albums: [Ranked] { get { albums_ } set { albums_ = newValue; Bridge.set("Stats.albums", newValue) } }
        fileprivate var hours_: [Double] = []
        var hours: [Double] { get { hours_ } set { hours_ = newValue; Bridge.set("Stats.hours", newValue) } }
        fileprivate var days_: [Double] = []
        var days: [Double] { get { days_ } set { days_ = newValue; Bridge.set("Stats.days", newValue) } }
        fileprivate var firstDay_: String = ""
        var firstDay: String { get { firstDay_ } set { firstDay_ = newValue; Bridge.set("Stats.first-day", newValue) } }
        fileprivate var lastDay_: String = ""
        var lastDay: String { get { lastDay_ } set { lastDay_ = newValue; Bridge.set("Stats.last-day", newValue) } }
        fileprivate var habits_: [Double] = []
        var habits: [Double] { get { habits_ } set { habits_ = newValue; Bridge.set("Stats.habits", newValue) } }
        fileprivate var canLastfm_: Bool = false
        var canLastfm: Bool { get { canLastfm_ } set { canLastfm_ = newValue; Bridge.set("Stats.can-lastfm", newValue) } }
        fileprivate var withLastfm_: Bool = false
        var withLastfm: Bool { get { withLastfm_ } set { withLastfm_ = newValue; Bridge.set("Stats.with-lastfm", newValue) } }
        fileprivate var loading_: Bool = false
        var loading: Bool { get { loading_ } set { loading_ = newValue; Bridge.set("Stats.loading", newValue) } }
        func load() { Bridge.call("Stats.load", []) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "period": guard let v: Int = Bridge.read(json) else { return nil }; return { stats.period_ = v }
            case "time": guard let v: String = Bridge.read(json) else { return nil }; return { stats.time_ = v }
            case "plays": guard let v: String = Bridge.read(json) else { return nil }; return { stats.plays_ = v }
            case "streak": guard let v: String = Bridge.read(json) else { return nil }; return { stats.streak_ = v }
            case "favourite-hour": guard let v: String = Bridge.read(json) else { return nil }; return { stats.favouriteHour_ = v }
            case "songs": guard let v: [Ranked] = Bridge.read(json) else { return nil }; return { stats.songs_ = v }
            case "artists": guard let v: [Ranked] = Bridge.read(json) else { return nil }; return { stats.artists_ = v }
            case "albums": guard let v: [Ranked] = Bridge.read(json) else { return nil }; return { stats.albums_ = v }
            case "hours": guard let v: [Double] = Bridge.read(json) else { return nil }; return { stats.hours_ = v }
            case "days": guard let v: [Double] = Bridge.read(json) else { return nil }; return { stats.days_ = v }
            case "first-day": guard let v: String = Bridge.read(json) else { return nil }; return { stats.firstDay_ = v }
            case "last-day": guard let v: String = Bridge.read(json) else { return nil }; return { stats.lastDay_ = v }
            case "habits": guard let v: [Double] = Bridge.read(json) else { return nil }; return { stats.habits_ = v }
            case "can-lastfm": guard let v: Bool = Bridge.read(json) else { return nil }; return { stats.canLastfm_ = v }
            case "with-lastfm": guard let v: Bool = Bridge.read(json) else { return nil }; return { stats.withLastfm_ = v }
            case "loading": guard let v: Bool = Bridge.read(json) else { return nil }; return { stats.loading_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Tilt {
        fileprivate var x_: Double = 0.0
        var x: Double { get { x_ } set { x_ = newValue; Bridge.set("Tilt.x", newValue) } }
        fileprivate var y_: Double = 0.0
        var y: Double { get { y_ } set { y_ = newValue; Bridge.set("Tilt.y", newValue) } }
        fileprivate var open_: Bool = false
        var open: Bool { get { open_ } set { open_ = newValue; Bridge.set("Tilt.open", newValue) } }
        fileprivate var fromX_: Double = 0.0
        var fromX: Double { get { fromX_ } set { fromX_ = newValue; Bridge.set("Tilt.from-x", newValue) } }
        fileprivate var fromY_: Double = 0.0
        var fromY: Double { get { fromY_ } set { fromY_ = newValue; Bridge.set("Tilt.from-y", newValue) } }
        fileprivate var fromSize_: Double = 0.0
        var fromSize: Double { get { fromSize_ } set { fromSize_ = newValue; Bridge.set("Tilt.from-size", newValue) } }
        fileprivate var fromRound_: Double = 0.0
        var fromRound: Double { get { fromRound_ } set { fromRound_ = newValue; Bridge.set("Tilt.from-round", newValue) } }
        func lift(_ v0: Double, _ v1: Double, _ v2: Double, _ v3: Double) { Bridge.call("Tilt.lift", [v0, v1, v2, v3]) }
        func watch(_ v0: Bool) { Bridge.call("Tilt.watch", [v0]) }
        func turn(_ v0: Double, _ v1: Double) async -> Double { await Bridge.ask("Tilt.turn", [v0, v1], or: 0.0) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "x": guard let v: Double = Bridge.read(json) else { return nil }; return { tilt.x_ = v }
            case "y": guard let v: Double = Bridge.read(json) else { return nil }; return { tilt.y_ = v }
            case "open": guard let v: Bool = Bridge.read(json) else { return nil }; return { tilt.open_ = v }
            case "from-x": guard let v: Double = Bridge.read(json) else { return nil }; return { tilt.fromX_ = v }
            case "from-y": guard let v: Double = Bridge.read(json) else { return nil }; return { tilt.fromY_ = v }
            case "from-size": guard let v: Double = Bridge.read(json) else { return nil }; return { tilt.fromSize_ = v }
            case "from-round": guard let v: Double = Bridge.read(json) else { return nil }; return { tilt.fromRound_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Together {
        fileprivate var phase_: Int = 0
        var phase: Int { get { phase_ } set { phase_ = newValue; Bridge.set("Together.phase", newValue) } }
        fileprivate var host_: Bool = false
        var host: Bool { get { host_ } set { host_ = newValue; Bridge.set("Together.host", newValue) } }
        fileprivate var code_: String = ""
        var code: String { get { code_ } set { code_ = newValue; Bridge.set("Together.code", newValue) } }
        fileprivate var shown_: String = ""
        var shown: String { get { shown_ } set { shown_ = newValue; Bridge.set("Together.shown", newValue) } }
        fileprivate var qr_: Picture = Picture()
        var qr: Picture { get { qr_ } set { qr_ = newValue; Bridge.set("Together.qr", newValue) } }
        fileprivate var invite_: String = ""
        var invite: String { get { invite_ } set { invite_ = newValue; Bridge.set("Together.invite", newValue) } }
        fileprivate var note_: String = ""
        var note: String { get { note_ } set { note_ = newValue; Bridge.set("Together.note", newValue) } }
        fileprivate var lost_: Bool = false
        var lost: Bool { get { lost_ } set { lost_ = newValue; Bridge.set("Together.lost", newValue) } }
        fileprivate var people_: [Person] = []
        var people: [Person] { get { people_ } set { people_ = newValue; Bridge.set("Together.people", newValue) } }
        fileprivate var joins_: [Person] = []
        var joins: [Person] { get { joins_ } set { joins_ = newValue; Bridge.set("Together.joins", newValue) } }
        fileprivate var wishes_: [Wish] = []
        var wishes: [Wish] { get { wishes_ } set { wishes_ = newValue; Bridge.set("Together.wishes", newValue) } }
        fileprivate var proposed_: [String] = []
        var proposed: [String] { get { proposed_ } set { proposed_ = newValue; Bridge.set("Together.proposed", newValue) } }
        fileprivate var failed_: String = ""
        var failed: String { get { failed_ } set { failed_ = newValue; Bridge.set("Together.failed", newValue) } }
        fileprivate var title_: String = ""
        var title: String { get { title_ } set { title_ = newValue; Bridge.set("Together.title", newValue) } }
        fileprivate var artist_: String = ""
        var artist: String { get { artist_ } set { artist_ = newValue; Bridge.set("Together.artist", newValue) } }
        fileprivate var name_: String = ""
        var name: String { get { name_ } set { name_ = newValue; Bridge.set("Together.name", newValue) } }
        fileprivate var letter_: String = ""
        var letter: String { get { letter_ } set { letter_ = newValue; Bridge.set("Together.letter", newValue) } }
        fileprivate var joining_: Bool = false
        var joining: Bool { get { joining_ } set { joining_ = newValue; Bridge.set("Together.joining", newValue) } }
        fileprivate var nameError_: String = ""
        var nameError: String { get { nameError_ } set { nameError_ = newValue; Bridge.set("Together.name-error", newValue) } }
        fileprivate var codeError_: String = ""
        var codeError: String { get { codeError_ } set { codeError_ = newValue; Bridge.set("Together.code-error", newValue) } }
        fileprivate var chosen_: String = ""
        var chosen: String { get { chosen_ } set { chosen_ = newValue; Bridge.set("Together.chosen", newValue) } }
        func tidy(_ v0: String) async -> String { await Bridge.ask("Together.tidy", [v0], or: "") }
        func letterAt(_ v0: String, _ v1: Int) async -> String { await Bridge.ask("Together.letter-at", [v0, v1], or: "") }
        func setName(_ v0: String) { Bridge.call("Together.set-name", [v0]) }
        func create() { Bridge.call("Together.create", []) }
        func join(_ v0: String) { Bridge.call("Together.join", [v0]) }
        func leave() { Bridge.call("Together.leave", []) }
        func retry() { Bridge.call("Together.retry", []) }
        func retrySong() { Bridge.call("Together.retry-song", []) }
        func copy() { Bridge.call("Together.copy", []) }
        func copyCode() { Bridge.call("Together.copy-code", []) }
        func answer(_ v0: String, _ v1: Bool) { Bridge.call("Together.answer", [v0, v1]) }
        func answerWish(_ v0: String, _ v1: Bool) { Bridge.call("Together.answer-wish", [v0, v1]) }
        func makeHost(_ v0: String) { Bridge.call("Together.make-host", [v0]) }
        func kick(_ v0: String) { Bridge.call("Together.kick", [v0]) }
        func block(_ v0: String) { Bridge.call("Together.block", [v0]) }
        func decide(_ v0: Bool) { Bridge.call("Together.decide", [v0]) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "phase": guard let v: Int = Bridge.read(json) else { return nil }; return { together.phase_ = v }
            case "host": guard let v: Bool = Bridge.read(json) else { return nil }; return { together.host_ = v }
            case "code": guard let v: String = Bridge.read(json) else { return nil }; return { together.code_ = v }
            case "shown": guard let v: String = Bridge.read(json) else { return nil }; return { together.shown_ = v }
            case "qr": guard let v: Picture = Bridge.read(json) else { return nil }; return { together.qr_ = v }
            case "invite": guard let v: String = Bridge.read(json) else { return nil }; return { together.invite_ = v }
            case "note": guard let v: String = Bridge.read(json) else { return nil }; return { together.note_ = v }
            case "lost": guard let v: Bool = Bridge.read(json) else { return nil }; return { together.lost_ = v }
            case "people": guard let v: [Person] = Bridge.read(json) else { return nil }; return { together.people_ = v }
            case "joins": guard let v: [Person] = Bridge.read(json) else { return nil }; return { together.joins_ = v }
            case "wishes": guard let v: [Wish] = Bridge.read(json) else { return nil }; return { together.wishes_ = v }
            case "proposed": guard let v: [String] = Bridge.read(json) else { return nil }; return { together.proposed_ = v }
            case "failed": guard let v: String = Bridge.read(json) else { return nil }; return { together.failed_ = v }
            case "title": guard let v: String = Bridge.read(json) else { return nil }; return { together.title_ = v }
            case "artist": guard let v: String = Bridge.read(json) else { return nil }; return { together.artist_ = v }
            case "name": guard let v: String = Bridge.read(json) else { return nil }; return { together.name_ = v }
            case "letter": guard let v: String = Bridge.read(json) else { return nil }; return { together.letter_ = v }
            case "joining": guard let v: Bool = Bridge.read(json) else { return nil }; return { together.joining_ = v }
            case "name-error": guard let v: String = Bridge.read(json) else { return nil }; return { together.nameError_ = v }
            case "code-error": guard let v: String = Bridge.read(json) else { return nil }; return { together.codeError_ = v }
            case "chosen": guard let v: String = Bridge.read(json) else { return nil }; return { together.chosen_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Tour {
        fileprivate var steps_: [TourStep] = []
        var steps: [TourStep] { get { steps_ } set { steps_ = newValue; Bridge.set("Tour.steps", newValue) } }
        fileprivate var open_: Bool = false
        var open: Bool { get { open_ } set { open_ = newValue; Bridge.set("Tour.open", newValue) } }
        fileprivate var step_: Int = 0
        var step: Int { get { step_ } set { step_ = newValue; Bridge.set("Tour.step", newValue) } }
        fileprivate var even_: Picture = Picture()
        var even: Picture { get { even_ } set { even_ = newValue; Bridge.set("Tour.even", newValue) } }
        fileprivate var odd_: Picture = Picture()
        var odd: Picture { get { odd_ } set { odd_ = newValue; Bridge.set("Tour.odd", newValue) } }
        fileprivate var evenSoft_: Picture = Picture()
        var evenSoft: Picture { get { evenSoft_ } set { evenSoft_ = newValue; Bridge.set("Tour.even-soft", newValue) } }
        fileprivate var oddSoft_: Picture = Picture()
        var oddSoft: Picture { get { oddSoft_ } set { oddSoft_ = newValue; Bridge.set("Tour.odd-soft", newValue) } }
        fileprivate var side_: Double = 0.0
        var side: Double { get { side_ } set { side_ = newValue; Bridge.set("Tour.side", newValue) } }
        fileprivate var top_: Double = 0.0
        var top: Double { get { top_ } set { top_ = newValue; Bridge.set("Tour.top", newValue) } }
        fileprivate var melt_: Double = 0.0
        var melt: Double { get { melt_ } set { melt_ = newValue; Bridge.set("Tour.melt", newValue) } }
        fileprivate var awaited_: Bool = false
        var awaited: Bool { get { awaited_ } set { awaited_ = newValue; Bridge.set("Tour.awaited", newValue) } }
        func turned() { Bridge.call("Tour.turned", []) }
        func done() { Bridge.call("Tour.done", []) }
        func go(_ v0: Int) { Bridge.call("Tour.go", [v0]) }
        func leave() { Bridge.call("Tour.leave", []) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "steps": guard let v: [TourStep] = Bridge.read(json) else { return nil }; return { tour.steps_ = v }
            case "open": guard let v: Bool = Bridge.read(json) else { return nil }; return { tour.open_ = v }
            case "step": guard let v: Int = Bridge.read(json) else { return nil }; return { tour.step_ = v }
            case "even": guard let v: Picture = Bridge.read(json) else { return nil }; return { tour.even_ = v }
            case "odd": guard let v: Picture = Bridge.read(json) else { return nil }; return { tour.odd_ = v }
            case "even-soft": guard let v: Picture = Bridge.read(json) else { return nil }; return { tour.evenSoft_ = v }
            case "odd-soft": guard let v: Picture = Bridge.read(json) else { return nil }; return { tour.oddSoft_ = v }
            case "side": guard let v: Double = Bridge.read(json) else { return nil }; return { tour.side_ = v }
            case "top": guard let v: Double = Bridge.read(json) else { return nil }; return { tour.top_ = v }
            case "melt": guard let v: Double = Bridge.read(json) else { return nil }; return { tour.melt_ = v }
            case "awaited": guard let v: Bool = Bridge.read(json) else { return nil }; return { tour.awaited_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Translator {
        fileprivate var engine_: Int = 0
        var engine: Int { get { engine_ } set { engine_ = newValue; Bridge.set("Translator.engine", newValue) } }
        fileprivate var services_: [String] = []
        var services: [String] { get { services_ } set { services_ = newValue; Bridge.set("Translator.services", newValue) } }
        fileprivate var service_: Int = 0
        var service: Int { get { service_ } set { service_ = newValue; Bridge.set("Translator.service", newValue) } }
        fileprivate var key_: String = ""
        var key: String { get { key_ } set { key_ = newValue; Bridge.set("Translator.key", newValue) } }
        fileprivate var model_: String = ""
        var model: String { get { model_ } set { model_ = newValue; Bridge.set("Translator.model", newValue) } }
        fileprivate var models_: [String] = []
        var models: [String] { get { models_ } set { models_ = newValue; Bridge.set("Translator.models", newValue) } }
        fileprivate var note_: String = ""
        var note: String { get { note_ } set { note_ = newValue; Bridge.set("Translator.note", newValue) } }
        func changedOptions() { Bridge.call("Translator.changed-options", []) }
        func findModels() { Bridge.call("Translator.find-models", []) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "engine": guard let v: Int = Bridge.read(json) else { return nil }; return { translator.engine_ = v }
            case "services": guard let v: [String] = Bridge.read(json) else { return nil }; return { translator.services_ = v }
            case "service": guard let v: Int = Bridge.read(json) else { return nil }; return { translator.service_ = v }
            case "key": guard let v: String = Bridge.read(json) else { return nil }; return { translator.key_ = v }
            case "model": guard let v: String = Bridge.read(json) else { return nil }; return { translator.model_ = v }
            case "models": guard let v: [String] = Bridge.read(json) else { return nil }; return { translator.models_ = v }
            case "note": guard let v: String = Bridge.read(json) else { return nil }; return { translator.note_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Update {
        fileprivate var busy_: Bool = false
        var busy: Bool { get { busy_ } set { busy_ = newValue; Bridge.set("Update.busy", newValue) } }
        fileprivate var failed_: Bool = false
        var failed: Bool { get { failed_ } set { failed_ = newValue; Bridge.set("Update.failed", newValue) } }
        fileprivate var state_: String = ""
        var state: String { get { state_ } set { state_ = newValue; Bridge.set("Update.state", newValue) } }
        fileprivate var note_: String = ""
        var note: String { get { note_ } set { note_ = newValue; Bridge.set("Update.note", newValue) } }
        fileprivate var progress_: Double = 0.0
        var progress: Double { get { progress_ } set { progress_ = newValue; Bridge.set("Update.progress", newValue) } }
        fileprivate var action_: String = ""
        var action: String { get { action_ } set { action_ = newValue; Bridge.set("Update.action", newValue) } }
        fileprivate var title_: String = ""
        var title: String { get { title_ } set { title_ = newValue; Bridge.set("Update.title", newValue) } }
        fileprivate var message_: String = ""
        var message: String { get { message_ } set { message_ = newValue; Bridge.set("Update.message", newValue) } }
        fileprivate var preview_: [NewsLine] = []
        var preview: [NewsLine] { get { preview_ } set { preview_ = newValue; Bridge.set("Update.preview", newValue) } }
        fileprivate var newsTitle_: String = ""
        var newsTitle: String { get { newsTitle_ } set { newsTitle_ = newValue; Bridge.set("Update.news-title", newValue) } }
        fileprivate var newsDate_: String = ""
        var newsDate: String { get { newsDate_ } set { newsDate_ = newValue; Bridge.set("Update.news-date", newValue) } }
        fileprivate var news_: [NewsLine] = []
        var news: [NewsLine] { get { news_ } set { news_ = newValue; Bridge.set("Update.news", newValue) } }
        fileprivate var newsDownload_: Bool = false
        var newsDownload: Bool { get { newsDownload_ } set { newsDownload_ = newValue; Bridge.set("Update.news-download", newValue) } }
        func check() { Bridge.call("Update.check", []) }
        func act() { Bridge.call("Update.act", []) }
        func cancel() { Bridge.call("Update.cancel", []) }
        func read() { Bridge.call("Update.read", []) }
        func openPage() { Bridge.call("Update.open-page", []) }
        func openLink(_ v0: String) { Bridge.call("Update.open-link", [v0]) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "busy": guard let v: Bool = Bridge.read(json) else { return nil }; return { update.busy_ = v }
            case "failed": guard let v: Bool = Bridge.read(json) else { return nil }; return { update.failed_ = v }
            case "state": guard let v: String = Bridge.read(json) else { return nil }; return { update.state_ = v }
            case "note": guard let v: String = Bridge.read(json) else { return nil }; return { update.note_ = v }
            case "progress": guard let v: Double = Bridge.read(json) else { return nil }; return { update.progress_ = v }
            case "action": guard let v: String = Bridge.read(json) else { return nil }; return { update.action_ = v }
            case "title": guard let v: String = Bridge.read(json) else { return nil }; return { update.title_ = v }
            case "message": guard let v: String = Bridge.read(json) else { return nil }; return { update.message_ = v }
            case "preview": guard let v: [NewsLine] = Bridge.read(json) else { return nil }; return { update.preview_ = v }
            case "news-title": guard let v: String = Bridge.read(json) else { return nil }; return { update.newsTitle_ = v }
            case "news-date": guard let v: String = Bridge.read(json) else { return nil }; return { update.newsDate_ = v }
            case "news": guard let v: [NewsLine] = Bridge.read(json) else { return nil }; return { update.news_ = v }
            case "news-download": guard let v: Bool = Bridge.read(json) else { return nil }; return { update.newsDownload_ = v }
            default: return nil
            }
        }
    }
    @Observable @MainActor final class Versions {
        fileprivate var wanted_: String = ""
        var wanted: String { get { wanted_ } set { wanted_ = newValue; Bridge.set("Versions.wanted", newValue) } }
        fileprivate var busy_: Bool = false
        var busy: Bool { get { busy_ } set { busy_ = newValue; Bridge.set("Versions.busy", newValue) } }
        fileprivate var problem_: String = ""
        var problem: String { get { problem_ } set { problem_ = newValue; Bridge.set("Versions.problem", newValue) } }
        fileprivate var manual_: Bool = false
        var manual: Bool { get { manual_ } set { manual_ = newValue; Bridge.set("Versions.manual", newValue) } }
        fileprivate var rows_: [ImportRow] = []
        var rows: [ImportRow] { get { rows_ } set { rows_ = newValue; Bridge.set("Versions.rows", newValue) } }
        fileprivate var link_: String = ""
        var link: String { get { link_ } set { link_ = newValue; Bridge.set("Versions.link", newValue) } }
        func choose(_ v0: Int) { Bridge.call("Versions.choose", [v0]) }
        func listen(_ v0: Int) { Bridge.call("Versions.listen", [v0]) }
        func paste(_ v0: String) { Bridge.call("Versions.paste", [v0]) }
        func automatic() { Bridge.call("Versions.automatic", []) }
        fileprivate nonisolated static func hear(_ name: Substring, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
            switch name {
            case "wanted": guard let v: String = Bridge.read(json) else { return nil }; return { versions.wanted_ = v }
            case "busy": guard let v: Bool = Bridge.read(json) else { return nil }; return { versions.busy_ = v }
            case "problem": guard let v: String = Bridge.read(json) else { return nil }; return { versions.problem_ = v }
            case "manual": guard let v: Bool = Bridge.read(json) else { return nil }; return { versions.manual_ = v }
            case "rows": guard let v: [ImportRow] = Bridge.read(json) else { return nil }; return { versions.rows_ = v }
            case "link": guard let v: String = Bridge.read(json) else { return nil }; return { versions.link_ = v }
            default: return nil
            }
        }
    }

    @Observable @MainActor final class Colors { fileprivate(set) var to = Palette() }
    @MainActor static let colors = Colors()
    @MainActor static let accounts = Accounts()
    @MainActor static let catalog = Catalog()
    @MainActor static let cinema = Cinema()
    @MainActor static let devices = Devices()
    @MainActor static let fresh = Fresh()
    @MainActor static let help = Help()
    @MainActor static let imports = Imports()
    @MainActor static let library = Library()
    @MainActor static let lists = Lists()
    @MainActor static let look = Look()
    @MainActor static let lyrics = Lyrics()
    @MainActor static let match = Match()
    @MainActor static let mini = Mini()
    @MainActor static let mix = Mix()
    @MainActor static let mixing = Mixing()
    @MainActor static let motion = Motion()
    @MainActor static let nav = Nav()
    @MainActor static let outside = Outside()
    @MainActor static let past = Past()
    @MainActor static let player = Player()
    @MainActor static let podcasts = Podcasts()
    @MainActor static let poster = Poster()
    @MainActor static let prefs = Prefs()
    @MainActor static let presence = Presence()
    @MainActor static let present = Present()
    @MainActor static let recap = Recap()
    @MainActor static let restoring = Restoring()
    @MainActor static let scan = Scan()
    @MainActor static let show = Show()
    @MainActor static let singers = Singers()
    @MainActor static let site = Site()
    @MainActor static let sound = Sound()
    @MainActor static let spots = Spots()
    @MainActor static let start = Start()
    @MainActor static let stats = Stats()
    @MainActor static let tilt = Tilt()
    @MainActor static let together = Together()
    @MainActor static let tour = Tour()
    @MainActor static let translator = Translator()
    @MainActor static let update = Update()
    @MainActor static let versions = Versions()

    /// Che cosa fare di un valore appena cambiato. `nil` se non lo si conosce.
    nonisolated static func hear(_ name: String, _ json: Data) -> (@MainActor @Sendable () -> Void)? {
        guard let dot = name.firstIndex(of: ".") else { return nil }
        let part = name[name.index(after: dot)...]
        switch name[..<dot] {
        case "Theme": guard let v: Palette = Bridge.read(json) else { return nil }; return { colors.to = v }
        case "Accounts": return Accounts.hear(part, json)
        case "Catalog": return Catalog.hear(part, json)
        case "Cinema": return Cinema.hear(part, json)
        case "Devices": return Devices.hear(part, json)
        case "Fresh": return Fresh.hear(part, json)
        case "Help": return Help.hear(part, json)
        case "Imports": return Imports.hear(part, json)
        case "Library": return Library.hear(part, json)
        case "Lists": return Lists.hear(part, json)
        case "Look": return Look.hear(part, json)
        case "Lyrics": return Lyrics.hear(part, json)
        case "Match": return Match.hear(part, json)
        case "Mini": return Mini.hear(part, json)
        case "Mix": return Mix.hear(part, json)
        case "Mixing": return Mixing.hear(part, json)
        case "Motion": return Motion.hear(part, json)
        case "Nav": return Nav.hear(part, json)
        case "Outside": return Outside.hear(part, json)
        case "Past": return Past.hear(part, json)
        case "Player": return Player.hear(part, json)
        case "Podcasts": return Podcasts.hear(part, json)
        case "Poster": return Poster.hear(part, json)
        case "Prefs": return Prefs.hear(part, json)
        case "Presence": return Presence.hear(part, json)
        case "Present": return Present.hear(part, json)
        case "Recap": return Recap.hear(part, json)
        case "Restoring": return Restoring.hear(part, json)
        case "Scan": return Scan.hear(part, json)
        case "Show": return Show.hear(part, json)
        case "Singers": return Singers.hear(part, json)
        case "Site": return Site.hear(part, json)
        case "Sound": return Sound.hear(part, json)
        case "Spots": return Spots.hear(part, json)
        case "Start": return Start.hear(part, json)
        case "Stats": return Stats.hear(part, json)
        case "Tilt": return Tilt.hear(part, json)
        case "Together": return Together.hear(part, json)
        case "Tour": return Tour.hear(part, json)
        case "Translator": return Translator.hear(part, json)
        case "Update": return Update.hear(part, json)
        case "Versions": return Versions.hear(part, json)
        default: return nil
        }
    }
}
