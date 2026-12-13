import ImageIO
import UniformTypeIdentifiers

func hasOpaquePixel(inPNG url: URL) -> Bool {
    let iend: [UInt8] = [0, 0, 0, 0, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82]
    guard let png = try? Data(contentsOf: url), png.suffix(iend.count).elementsEqual(iend),
          let source = CGImageSourceCreateWithData(png as CFData, nil),
          CGImageSourceGetType(source) == UTType.png.identifier as CFString,
          let image = CGImageSourceCreateImageAtIndex(source, 0, [kCGImageSourceShouldCacheImmediately: true] as CFDictionary),
          CGImageSourceGetStatusAtIndex(source, 0) == .statusComplete,
          let context = CGContext(data: nil, width: image.width, height: image.height, bitsPerComponent: 8,
                                  bytesPerRow: image.width, space: CGColorSpaceCreateDeviceGray(),
                                  bitmapInfo: CGImageAlphaInfo.alphaOnly.rawValue),
          let data = context.data else { return false }
    context.setBlendMode(.copy)
    context.draw(image, in: CGRect(x: 0, y: 0, width: image.width, height: image.height))
    return withExtendedLifetime(context) {
        UnsafeRawBufferPointer(start: data, count: image.width * image.height).contains(255)
    }
}
