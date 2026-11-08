// Invoked only by an explicit paste in the companion composer. Never changes the clipboard.
import AppKit
import Foundation

func reply(_ value: [String: Any]) {
    let data = try! JSONSerialization.data(withJSONObject: value, options: [.sortedKeys])
    print(String(data: data, encoding: .utf8)!)
}
do {
    guard CommandLine.arguments.count == 2 else { throw NSError(domain: "Paste", code: 1, userInfo: [NSLocalizedDescriptionKey: "Missing attachment folder."]) }
    let board = NSPasteboard.general
    let images = board.readObjects(forClasses: [NSImage.self], options: nil) as? [NSImage] ?? []
    var source = images.first
    if source == nil, let urls = board.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL], let url = urls.first {
        source = NSImage(contentsOf: url)
    }
    guard let source = source, let tiff = source.tiffRepresentation, let bitmap = NSBitmapImageRep(data: tiff) else {
        reply(["empty": true]); exit(0)
    }
    guard bitmap.pixelsWide > 0, bitmap.pixelsHigh > 0, bitmap.pixelsWide <= 16000, bitmap.pixelsHigh <= 16000 else {
        throw NSError(domain: "Paste", code: 2, userInfo: [NSLocalizedDescriptionKey: "Image dimensions are too large. Paste a smaller image."])
    }
    guard let png = bitmap.representation(using: .png, properties: [:]), png.count <= 20 * 1024 * 1024 else {
        throw NSError(domain: "Paste", code: 3, userInfo: [NSLocalizedDescriptionKey: "Image exceeds 20 MB. Paste a smaller image."])
    }
    let folder = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
    let name = UUID().uuidString.lowercased() + ".png"
    let file = folder.appendingPathComponent(name)
    try png.write(to: file, options: .atomic)
    try FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: file.path)
    reply(["path": file.path, "preview": "attachments/companion/" + name, "width": bitmap.pixelsWide, "height": bitmap.pixelsHigh])
} catch {
    reply(["error": error.localizedDescription]); exit(1)
}
