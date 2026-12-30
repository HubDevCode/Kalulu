import SwiftUI

/// Una versione nuova di Kalulu.
struct UpdateSheet: View {
    @Environment(\.colors) private var colors
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        SheetPage(title: K.update.title) {
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    Text(K.update.message).foregroundStyle(colors.onSurfaceVariant)
                    if !K.update.preview.isEmpty {
                        Text(tr("What's new")).font(.headline).foregroundStyle(colors.primary).accessibilityAddTraits(.isHeader)
                        NewsLines(lines: K.update.preview)
                    }
                }
                .padding(16)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .safeAreaBar(edge: .bottom) {
                HStack(spacing: 10) {
                    WideButton(tr("Not now"), fills: true) { dismiss() }
                    WideButton(K.update.action, icon: "arrow.down.circle", main: true, fills: true) { dismiss(); K.update.act() }
                }
                .padding(16)
            }
        }
    }
}

/// Che cosa porta una versione.
struct NewsSheet: View {
    @Environment(\.colors) private var colors
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        SheetPage(title: K.update.newsTitle) {
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    if !K.update.newsDate.isEmpty { Text(K.update.newsDate).font(.footnote).foregroundStyle(colors.onSurfaceVariant) }
                    NewsLines(lines: K.update.news)
                }
                .padding(16)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .safeAreaBar(edge: .bottom) {
                HStack(spacing: 10) {
                    WideButton(tr("Open on GitHub"), icon: "arrow.up.right.square", fills: true) { K.update.openPage() }
                    if K.update.newsDownload {
                        WideButton(K.update.action, icon: "arrow.down.circle", main: true, fills: true) { dismiss(); K.update.act() }
                    }
                }
                .padding(16)
            }
        }
    }
}

private struct NewsLines: View {
    let lines: [K.NewsLine]
    @Environment(\.colors) private var colors

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            ForEach(lines.indices, id: \.self) { i in
                let line = lines[i]
                // 1 è un titolo, 2 il punto di un elenco.
                HStack(alignment: .firstTextBaseline, spacing: 10) {
                    if line.kind == 2 { Circle().fill(colors.primary).frame(width: 6, height: 6).alignmentGuide(.firstTextBaseline) { $0[.bottom] + 3 }.accessibilityHidden(true) }
                    Text(line.text)
                        .font(.system(size: line.kind == 1 ? 17 : 15, weight: line.kind == 1 ? .semibold : .regular))
                        .foregroundStyle(line.kind == 1 ? colors.primary : colors.onSurface)
                }
                .padding(.top, line.kind == 1 ? 8 : 0)
                .accessibilityAddTraits(line.kind == 1 ? .isHeader : [])
            }
        }
        .textSelection(.enabled)
    }
}

struct ReportSheet: View {
    @Environment(\.colors) private var colors

    var body: some View {
        let report = K.help.report
        SheetPage(title: tr("Error reports")) {
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    if report.isEmpty {
                        Nothing(title: tr("No errors: all good."))
                    } else {
                        Text(tr("Kalulu closed unexpectedly. The report stays on this") + " " + K.look.here + tr("; names, keys and addresses have already been removed.")).foregroundStyle(colors.onSurfaceVariant)
                        Panel { Text(report).font(.system(size: 12, design: .monospaced)).foregroundStyle(colors.onSurface).textSelection(.enabled) }
                    }
                }
                .padding(16)
            }
            .safeAreaBar(edge: .bottom) {
                if !report.isEmpty {
                    HStack(spacing: 10) {
                        WideButton(tr("Delete all"), icon: "trash", fills: true) { K.help.clearReports() }
                        WideButton(tr("Copy"), icon: "doc.on.doc", main: true, fills: true) { K.help.copyReport() }
                    }
                    .padding(16)
                }
            }
        }
    }
}

/// Ciò che un altro Kalulu ha pronto per questo telefono.
struct GiftSheet: View {
    @Environment(\.colors) private var colors

    var body: some View {
        SheetPage(title: tr("From your computer"), detents: [.medium]) {
            VStack(spacing: 16) {
                Image(systemName: K.present.film ? "film" : "photo").font(.system(size: 44)).foregroundStyle(colors.primary).padding(.top, 12).accessibilityHidden(true)
                Text((K.present.film ? tr("There's a video ready to share") : tr("There's an image ready to share")) + " (" + K.present.from + ").")
                    .foregroundStyle(colors.onSurface)
                    .multilineTextAlignment(.center)
                if !K.present.error.isEmpty { Text(K.present.error).foregroundStyle(colors.tertiary) }
                if K.present.busy { ProgressView(value: min(1, max(0, K.present.part))) }
                // Su iPhone le storie di Instagram stanno tra le app del foglio di condivisione.
                WideButton(tr("Choose the app"), icon: "square.and.arrow.up", main: true, fills: true) { K.present.take(false) }.disabled(K.present.busy)
                Spacer(minLength: 0)
            }
            .padding(16)
        }
    }
}

/// Da quale copia ripartire, poi che cosa fare dei dati di adesso.
struct BackupSheet: View {
    @Environment(\.colors) private var colors
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        SheetPage(title: tr("Restore backup")) {
            List {
                if K.restoring.picking { copies } else { ways }
            }
            .disabled(K.restoring.busy)
            .overlay { if K.restoring.busy { LoadingShape() } }
        }
    }

    @ViewBuilder private var copies: some View {
        Section {
            let copies = K.restoring.copies
            ForEach(copies.indices, id: \.self) { i in
                way(copies[i].title, copies[i].note, copies[i].safety ? "arrow.counterclockwise" : "clock.arrow.circlepath") { K.restoring.open(i) }
            }
        }
        .glassRow(colors)
        Section {
            Button(tr("Choose another file"), systemImage: "folder") { K.restoring.other() }
        }
        .glassRow(colors)
    }

    private var ways: some View {
        Section {
            way(tr("Merge with what I have"), tr("Adds the songs, playlists and history you're missing. Your settings stay as they are."), "plus") { dismiss(); K.restoring.choose(true) }
            way(tr("Replace everything"), tr("Your current library and settings will be replaced with those in the backup."), "arrow.counterclockwise") { dismiss(); K.restoring.choose(false) }
        } footer: {
            Text(tr("Either way, Kalulu first saves a copy of your current data."))
        }
        .glassRow(colors)
    }

    private func way(_ title: String, _ note: String, _ icon: String, _ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 14) {
                Image(systemName: icon).font(.system(size: 20)).foregroundStyle(colors.primary).frame(width: 30)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).fontWeight(.semibold).foregroundStyle(colors.onSurface)
                    if !note.isEmpty { Text(note).font(.footnote).foregroundStyle(colors.onSurfaceVariant) }
                }
            }
            .padding(.vertical, 4)
        }
    }
}
