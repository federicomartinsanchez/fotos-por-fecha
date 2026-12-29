import SwiftUI
import AppKit

@main
struct Smoke {
    @MainActor static func main() throws {
        let app = NSApplication.shared
        app.applicationIconImage = NSImage(contentsOfFile: "target/Fotos.icns")
        let m = Organizer()
        let view = NSHostingView(rootView: Content(model: m))
        let window = NSWindow(contentRect: NSRect(x:0,y:0,width:960,height:590), styleMask: [.titled], backing: .buffered, defer: false)
        window.contentView = view
        func snapshot(_ name: String) throws {
            RunLoop.main.run(until: Date().addingTimeInterval(0.25))
            view.layoutSubtreeIfNeeded()
            let data = view.bitmapImageRepForCachingDisplay(in:view.bounds)!
            view.cacheDisplay(in:view.bounds,to:data)
            try data.representation(using:.png,properties:[:])!.write(to:URL(fileURLWithPath:"target/\(name).png"))
        }
        let manager = FileManager.default
        let dir = manager.temporaryDirectory.appendingPathComponent("Fotos de viaje " + UUID().uuidString)
        try manager.createDirectory(at:dir,withIntermediateDirectories:false)
        defer { try? manager.removeItem(at:dir) }
        let files = ["original.heic","original.jpg","iptc.jpg","undated.jpg","camera.mov","trip.mp4"]
        for file in files {
            try manager.copyItem(at:URL(fileURLWithPath:"tests/fixtures/\(file)"),to:dir.appendingPathComponent(file))
        }
        func run(_ op: Operation) {
            m.start(op)
            let end = Date().addingTimeInterval(12)
            while m.busy != nil && Date() < end {
                RunLoop.main.run(until:Date().addingTimeInterval(0.03))
            }
            precondition(m.busy == nil && m.warning == nil)
        }
        try snapshot("welcome")
        run(.scan(dir))
        precondition(m.ready == 5 && m.items.count == 6 && m.readyVideos == 2 && m.counts[.undated] == 1)
        try snapshot("preview")
        m.media = .videos
        precondition(m.visible.count == 2 && m.visible.allSatisfy { $0.isVideo && $0.editable })
        precondition(m.ready == 2 && m.mediaCount == 2)
        run(.move(m.media))
        precondition(m.counts[.moved] == 2 && m.ready == 0)
        precondition(manager.fileExists(atPath: dir.appendingPathComponent("original.jpg").path))
        m.media = .images
        precondition(m.visible.count == 4)
        m.filter = .undated
        m.selection = Set(m.visible.map(\.id))
        precondition(m.editableSelection.count == 1)
        run(.assign(m.editableSelection, 2019, 8))
        precondition(m.ready == 4 && m.readyVideos == 0)
        run(.move(m.media))
        m.media = .all
        precondition(m.counts[.moved] == 6)
        for row in m.items {
            let from = URL(fileURLWithPath: "tests/fixtures/\(row.source)")
            let to = dir.appendingPathComponent(row.target)
            precondition(manager.contentsEqual(atPath:from.path,andPath:to.path))
        }
        run(.scan(dir))
        precondition(m.ready == 0 && m.counts[.inPlace] == 5 && m.counts[.undated] == 1)
        print("OK · SwiftUI → Rust → ImageIO → 4 fotos y 2 vídeos intactos y 0 pendientes al repetir")
    }
}
