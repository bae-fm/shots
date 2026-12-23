import CoreGraphics
import Foundation

/// The pictures of a scene that could not be cut out of its backdrop, which
/// the capture writes beside the shots, so that a person can see what the
/// harness refused.
enum RefusedPictures {
    /// Why scene `id` failed with `error`, for a person to read. When `cutOut`
    /// refused the scene's pictures, writes each pair it refused into `out`,
    /// the folder of the shots, and names the files. The checker reads no
    /// shot from these names.
    static func keep(
        from error: any Error,
        of id: String,
        in out: URL
    ) -> String {
        guard let pairs = (error as? ShotError)?.refusedPairs, !pairs.isEmpty
        else { return "\(error)" }
        var files: [String] = []
        do {
            for (index, pair) in pairs.enumerated() {
                for (image, shade) in [
                    (pair.overBlack, "black"), (pair.overWhite, "white"),
                ] {
                    let file =
                        "\(id)@macos.refused-\(index + 1)-over-\(shade).png"
                    let png = try ShotRenderer.png(
                        image,
                        size: CGSize(
                            width: CGFloat(image.width)
                                / CGFloat(ShotRenderer.scale),
                            height: CGFloat(image.height)
                                / CGFloat(ShotRenderer.scale)
                        ),
                        sceneId: id
                    )
                    try png.write(to: out.appendingPathComponent(file))
                    files.append(file)
                }
            }
        }
        catch let unwritten {
            return "\(error). The harness could not write the pictures "
                + "it compared beside the shots: \(unwritten)"
        }
        return "\(error). The harness wrote the pictures it compared "
            + "beside the shots, in " + files.joined(separator: ", ")
    }
}
