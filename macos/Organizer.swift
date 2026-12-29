import AppKit
import SwiftUI

enum Status: UInt8, CaseIterable {
    case ready, inPlace, undated, issue, moved

    var title: String {
        switch self {
        case .ready: "Por mover"
        case .inPlace: "En su sitio"
        case .undated: "Sin fecha"
        case .issue: "Errores"
        case .moved: "Movidos"
        }
    }

    var symbol: String {
        switch self {
        case .ready: "arrow.right.circle"
        case .inPlace: "checkmark.circle"
        case .undated: "questionmark.circle"
        case .issue: "exclamationmark.triangle"
        case .moved: "checkmark.circle.fill"
        }
    }

    var color: Color {
        switch self {
        case .ready: .accentColor
        case .inPlace: .secondary
        case .undated: .orange
        case .issue: .red
        case .moved: .green
        }
    }
}

enum MediaFilter: String, CaseIterable {
    case all = "Todos", images = "Fotos", videos = "Vídeos"
}

struct MediaItem: Identifiable {
    let id: Int
    let source, target: String
    let status: Status
    let isVideo: Bool
    let note: String
    var editable: Bool {
        status == .undated || (isVideo && (status == .ready || status == .inPlace))
    }
    var filename: String { (source as NSString).lastPathComponent }
    var folder: String { (source as NSString).deletingLastPathComponent }
    var destination: String { (target as NSString).deletingLastPathComponent }
}

enum Operation {
    case scan(URL), move(MediaFilter), assign([Int], Int, Int)

    var title: String {
        switch self {
        case .scan: "Buscando fotos y vídeos…"
        case .move: "Moviendo archivos…"
        case .assign: "Actualizando la vista previa…"
        }
    }
}

// One worker owns the Rust handle. UI updates only use immutable snapshots.
private final class Worker: @unchecked Sendable {
    private let queue = DispatchQueue(label: "fotos.engine", qos: .userInitiated)
    private var plan: UnsafeMutableRawPointer?
    private var items = [MediaItem]()
    private var failure: String?
    private let lock = NSLock()
    private var stopped = false
    private var lastUpdate = 0.0
    private var report: ((Int, Int) -> Void)?

    deinit { fp_free(plan) }

    func stop() { lock.withLock { stopped = true } }

    private func tick(_ n: Int, _ total: Int) -> UInt8 {
        if lock.withLock({ stopped }) { return 0 }
        let now = ProcessInfo.processInfo.systemUptime
        if now - lastUpdate > 0.12 {
            lastUpdate = now
            report?(n, total)
        }
        return 1
    }

    private static func from(_ ctx: UnsafeMutableRawPointer?) -> Worker {
        Unmanaged<Worker>.fromOpaque(ctx!).takeUnretainedValue()
    }

    func run(_ op: Operation, update: @escaping (Int, Int) -> Void,
             completion: @escaping ([MediaItem]?, String?, Bool) -> Void) {
        lock.withLock { stopped = false }
        queue.async { [self] in
            let ctx = Unmanaged.passUnretained(self).toOpaque()
            report = update
            lastUpdate = 0
            failure = nil
            let callback: FPProgress = { ctx, n, total in Worker.from(ctx).tick(n, total) }
            switch op {
            case .scan(let url):
                let result = url.withUnsafeFileSystemRepresentation { path in
                    fp_scan(path, ctx, callback, { ctx, text in
                        Worker.from(ctx).failure = String(cString: text!)
                    })
                }
                if let result {
                    fp_free(plan)
                    plan = result
                }
            case .move(let scope):
                fp_move(plan, scope == .videos ? 0 : 1, scope == .images ? 0 : 1, ctx, callback)
            case let .assign(indices, year, month):
                fp_assign(plan, indices, indices.count, UInt16(year), UInt16(month))
            }
            report = nil
            let cancelled = lock.withLock { stopped }
            if failure == nil {
                fp_rows(plan, ctx, { ctx, index, src, dst, state, video, note in
                    Worker.from(ctx).items.append(MediaItem(id: index, source: String(cString: src!),
                        target: String(cString: dst!), status: Status(rawValue: state)!,
                        isVideo: video != 0, note: String(cString: note!)))
                })
            }
            completion(failure == nil ? items : nil, cancelled ? nil : failure, cancelled)
            items = []
        }
    }
}

@MainActor
final class Organizer: ObservableObject {
    @Published private(set) var root: URL?
    @Published private(set) var items = [MediaItem]()
    private var totals = [MediaFilter: [Status: Int]]()
    var counts: [Status: Int] { totals[media, default: [:]] }
    var mediaCount: Int { counts.values.reduce(0, +) }
    @Published private(set) var busy: Operation?
    @Published private(set) var progress = (0, 0)
    @Published var warning: String?
    @Published var message: String?
    @Published var filter: Status?
    @Published var media: MediaFilter = .all
    var readyVideos: Int { media == .images ? 0 : totals[.videos]?[.ready] ?? 0 }
    var moveTitle: String {
        switch media {
        case .all: ready == 1 ? "Mover 1 archivo…" : "Mover \(ready) archivos…"
        case .images: ready == 1 ? "Mover 1 foto…" : "Mover \(ready) fotos…"
        case .videos: ready == 1 ? "Mover 1 vídeo…" : "Mover \(ready) vídeos…"
        }
    }
    @Published var search = ""
    @Published var selection = Set<Int>()
    @Published var stopping = false
    private let worker = Worker()

    var ready: Int { counts[.ready, default: 0] }
    var visible: [MediaItem] {
        if filter == nil && media == .all && search.isEmpty { return items }
        return items.filter { row in
            (filter == nil || row.status == filter) &&
            (media == .all || (media == .videos) == row.isVideo) &&
            (search.isEmpty || row.source.localizedStandardContains(search)
             || row.target.localizedStandardContains(search))
        }
    }
    var editableSelection: [Int] {
        selection.filter { items.indices.contains($0) && items[$0].editable }.sorted()
    }

    func choose() {
        guard busy == nil else { return }
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.allowsMultipleSelection = false
        panel.prompt = "Analizar carpeta"
        panel.message = "Se incluirán las subcarpetas. Podrás revisar los cambios antes de mover las fotos y los vídeos."
        if panel.runModal() == .OK, let url = panel.url { start(.scan(url)) }
    }

    func start(_ operation: Operation) {
        guard busy == nil else { return }
        busy = operation
        progress = (0, 0)
        stopping = false
        let previous = counts[.moved, default: 0]
        worker.run(operation, update: { [weak self] n, total in
            DispatchQueue.main.async { self?.progress = (n, total) }
        }, completion: { [weak self] rows, error, stopped in
            DispatchQueue.main.async {
                guard let self else { return }
                self.busy = nil
                self.warning = error
                guard let rows else { return }
                self.items = rows
                self.totals = rows.reduce(into: [:]) { counts, row in
                    counts[.all, default: [:]][row.status, default: 0] += 1
                    counts[row.isVideo ? .videos : .images, default: [:]][row.status, default: 0] += 1
                }
                self.selection.removeAll()
                self.search = ""
                self.filter = nil
                switch operation {
                case .scan(let url):
                    self.media = .all
                    self.root = url
                    self.message = nil
                case .move:
                    let moved = self.counts[.moved, default: 0] - previous
                    let errors = self.counts[.issue, default: 0]
                    self.message = (stopped ? "Proceso detenido. " : "") + "Archivos movidos: \(moved)." +
                        (errors > 0 ? " Revisa los errores (\(errors))." : "")
                case .assign:
                    self.message = "Fecha asignada en la vista previa. Los metadatos se conservarán."
                }
            }
        })
    }

    func cancel() {
        stopping = true
        worker.stop()
    }

    func reveal(_ item: MediaItem) {
        guard let root else { return }
        let path = item.status == .moved ? item.target : item.source
        NSWorkspace.shared.activateFileViewerSelecting([root.appendingPathComponent(path)])
    }
}
