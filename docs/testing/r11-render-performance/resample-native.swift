// R11 screenshot-only re-probe when the Inspector clips the registration board.
// Requires macOS AppKit to decode the already captured lossless PNGs.
import AppKit
import Foundation

let root = URL(fileURLWithPath: CommandLine.arguments[1])
let scenes = ["pan", "drag", "zoom"]
let probes = ["maskInterior": [445.0, 342.0], "outsideBlur": [28.0, 192.0]]
var records: [[String: Any]] = []

for rep in 1...3 {
    for scene in scenes {
        let directory = root.appendingPathComponent("ordinary-effects-\(scene)-\(rep)")
        let trace = try JSONSerialization.jsonObject(
            with: Data(contentsOf: directory.appendingPathComponent("trace.json"))
        ) as! [String: Any]
        let dpr = (trace["viewport"] as! [Double])[2]
        var result: [[String: Any]] = []
        for (stem, vpKey) in [("before", "view_before"), ("last-active", "view_after"), ("settled", "view_after")] {
            let viewport = trace[vpKey] as! [String: Double]
            let bitmap = NSBitmapImageRep(data: try Data(contentsOf: directory.appendingPathComponent("\(stem).png")))!
            var colors: [String: Any] = [:]
            for (label, xy) in probes {
                let x = Int((viewport["pan_x"]! + xy[0] * viewport["zoom"]!) * dpr)
                let y = Int((viewport["pan_y"]! + xy[1] * viewport["zoom"]!) * dpr)
                precondition(bitmap.bitsPerSample == 8 && bitmap.samplesPerPixel >= 3)
                var raw = Array(repeating: 0, count: bitmap.samplesPerPixel)
                bitmap.getPixel(&raw, atX: x, y: y)
                colors[label] = ["xy": [x, y], "rgb": Array(raw.prefix(3))]
            }
            result.append(["source": "\(directory.lastPathComponent)/\(stem).png", "pixels": colors])
        }
        records.append(["gesture": scene, "rep": rep, "samples": result])
    }
}
let output = try JSONSerialization.data(withJSONObject: records, options: [.prettyPrinted, .sortedKeys])
print(String(decoding: output, as: UTF8.self))
