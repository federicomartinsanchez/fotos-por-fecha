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
        case .moved: "Movidas"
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

struct Photo: Identifiable {
    let id: Int
    let source, target: String
    let status: Status
    let note: String
    var filename: String { (source as NSString).lastPathComponent }
    var folder: String { (source as NSString).deletingLastPathComponent }
    var destination: String { (target as NSString).deletingLastPathComponent }
}

enum Operation {
    case scan(URL), move, assign([Int], Int, Int)

    var title: String {
        switch self {
        case .scan: "Buscando fotos…"
        case .move: "Moviendo fotos…"
        case .assign: "Actualizando la vista previa…"
        }
    }
}

// One worker owns the Rust handle. UI updates only use immutable snapshots.
private final class Worker: @unchecked Sendable {
    private let queue = DispatchQueue(label: "fotos.engine", qos: .userInitiated)
    private var plan: UnsafeMutableRawPointer?
    private var photos = [Photo]()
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
             completion: @escaping ([Photo]?, String?, Bool) -> Void) {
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
            case .move:
                fp_move(plan, ctx, callback)
            case let .assign(indices, year, month):
                fp_assign(plan, indices, indices.count, UInt16(year), UInt16(month))
            }
            report = nil
            let cancelled = lock.withLock { stopped }
            if failure == nil {
                fp_rows(plan, ctx, { ctx, index, src, dst, state, note in
                    Worker.from(ctx).photos.append(Photo(id: index, source: String(cString: src!),
                        target: String(cString: dst!), status: Status(rawValue: state)!,
                        note: String(cString: note!)))
                })
            }
            completion(failure == nil ? photos : nil, cancelled ? nil : failure, cancelled)
            photos = []
        }
    }
}

@MainActor
final class Organizer: ObservableObject {
    @Published private(set) var root: URL?
    @Published private(set) var photos = [Photo]()
    @Published private(set) var counts = [Status: Int]()
    @Published private(set) var busy: Operation?
    @Published private(set) var progress = (0, 0)
    @Published var warning: String?
    @Published var message: String?
    @Published var filter: Status?
    @Published var search = ""
    @Published var selection = Set<Int>()
    @Published var stopping = false
    private let worker = Worker()

    var ready: Int { counts[.ready, default: 0] }
    var visible: [Photo] {
        if filter == nil && search.isEmpty { return photos }
        return photos.filter { row in
            (filter == nil || row.status == filter) &&
            (search.isEmpty || row.source.localizedStandardContains(search)
             || row.target.localizedStandardContains(search))
        }
    }
    var undatedSelection: [Int] {
        selection.filter { photos.indices.contains($0) && photos[$0].status == .undated }.sorted()
    }

    func choose() {
        guard busy == nil else { return }
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.allowsMultipleSelection = false
        panel.prompt = "Analizar carpeta"
        panel.message = "Se incluirán las subcarpetas. Podrás revisar los cambios antes de mover las fotos."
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
                self.photos = rows
                self.counts = rows.reduce(into: [:]) { $0[$1.status, default: 0] += 1 }
                self.selection.removeAll()
                self.search = ""
                self.filter = nil
                switch operation {
                case .scan(let url):
                    self.root = url
                    self.message = nil
                case .move:
                    let moved = self.counts[.moved, default: 0] - previous
                    let errors = self.counts[.issue, default: 0]
                    self.message = (stopped ? "Proceso detenido. " : "") + "Fotos movidas: \(moved)." +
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

    func reveal(_ photo: Photo) {
        guard let root else { return }
        let path = photo.status == .moved ? photo.target : photo.source
        NSWorkspace.shared.activateFileViewerSelecting([root.appendingPathComponent(path)])
    }
}
