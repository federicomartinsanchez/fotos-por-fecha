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
        let files = ["original.heic","original.jpg","iptc.jpg","undated.jpg"]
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
        precondition(m.ready == 3 && m.photos.count == 4 && m.counts[.undated] == 1)
        try snapshot("preview")
        m.filter = .undated
        m.selection = Set(m.visible.map(\.id))
        precondition(m.undatedSelection.count == 1)
        run(.assign(m.undatedSelection, 2019, 8))
        precondition(m.ready == 4)
        run(.move)
        precondition(m.counts[.moved] == 4)
        for row in m.photos {
            let from = URL(fileURLWithPath: "tests/fixtures/\(row.source)")
            let to = dir.appendingPathComponent(row.target)
            precondition(manager.contentsEqual(atPath:from.path,andPath:to.path))
        }
        run(.scan(dir))
        precondition(m.ready == 0 && m.counts[.inPlace] == 3 && m.counts[.undated] == 1)
        print("OK · SwiftUI → Rust → ImageIO → 4 fotos intactas y 0 pendientes al repetir")
    }
}
