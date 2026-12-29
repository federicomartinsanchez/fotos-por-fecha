// Draw the application icon at each native resolution using Core Graphics.
import CoreGraphics
import Foundation
import ImageIO

func color(_ hex: Int) -> CGColor {
    CGColor(red: CGFloat(hex >> 16) / 255, green: CGFloat(hex >> 8 & 255) / 255,
            blue: CGFloat(hex & 255) / 255, alpha: 1)
}

func draw(_ size: Int, to filename: String) {
    let c = CGContext(data: nil, width: size, height: size, bitsPerComponent: 8, bytesPerRow: 0,
                      space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    c.scaleBy(x: CGFloat(size)/1024, y: CGFloat(size)/1024)
    func rounded(_ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat, _ r: CGFloat) -> CGPath {
        CGPath(roundedRect: CGRect(x:x,y:y,width:w,height:h), cornerWidth:r, cornerHeight:r, transform:nil)
    }
    func fill(_ shape: CGPath, _ rgb: Int, shadow: Bool = false) {
        c.saveGState()
        if shadow { c.setShadow(offset: CGSize(width:0,height:-12), blur:24, color:CGColor(gray:0,alpha:0.22)) }
        c.addPath(shape); c.setFillColor(color(rgb)); c.fillPath()
        c.restoreGState()
    }
    func gradient(_ shape: CGPath, _ a: Int, _ b: Int) {
        let bounds = shape.boundingBox
        c.saveGState(); c.addPath(shape); c.clip()
        let ramp = CGGradient(colorsSpace: nil, colors:[color(a),color(b)] as CFArray, locations:nil)!
        c.drawLinearGradient(ramp, start: CGPoint(x:0,y:bounds.minY), end: CGPoint(x:0,y:bounds.maxY), options:[])
        c.restoreGState()
    }
    let base = rounded(100,100,824,824,186)
    fill(base,0x075954,shadow:true)
    gradient(base,0x055b60,0x28b2a1)
    c.saveGState()
    c.translateBy(x:512,y:558)
    c.rotate(by:0.14)
    fill(rounded(-280,-214,560,428,45),0xffcf82,shadow:true)
    c.restoreGState()
    c.saveGState()
    c.translateBy(x:522,y:538)
    c.rotate(by:-0.085)
    fill(rounded(-273,-232,546,464,38),0xfffdf3,shadow:true)
    let photo = rounded(-241,-200,482,400,16)
    gradient(photo,0xffd697,0x92dcd9)
    c.addPath(photo); c.clip()
    c.setFillColor(color(0xfff5c2))
    c.fillEllipse(in: CGRect(x:68,y:26,width:114,height:114))
    let hills = CGMutablePath()
    hills.move(to:CGPoint(x:-260,y:10))
    hills.addCurve(to:CGPoint(x:270,y:-42),control1:CGPoint(x:-15,y:136),control2:CGPoint(x:-73,y:-169))
    hills.addLine(to:CGPoint(x:270,y:-240)); hills.addLine(to:CGPoint(x:-260,y:-240)); hills.closeSubpath()
    fill(hills,0x30908b)
    let front = CGMutablePath()
    front.move(to:CGPoint(x:-260,y:-103))
    front.addCurve(to:CGPoint(x:270,y:7),control1:CGPoint(x:5,y:-186),control2:CGPoint(x:56,y:58))
    front.addLine(to:CGPoint(x:270,y:-240)); front.addLine(to:CGPoint(x:-260,y:-240)); front.closeSubpath()
    fill(front,0x125461)
    c.restoreGState()
    let folder = CGMutablePath()
    folder.move(to:CGPoint(x:245,y:497));folder.addLine(to:CGPoint(x:423,y:497))
    folder.addCurve(to:CGPoint(x:543,y:439),control1:CGPoint(x:469,y:497),control2:CGPoint(x:469,y:439))
    folder.addLine(to:CGPoint(x:779,y:439))
    folder.addQuadCurve(to:CGPoint(x:821,y:389),control:CGPoint(x:827,y:439))
    folder.addLine(to:CGPoint(x:801,y:292));folder.addQuadCurve(to:CGPoint(x:742,y:244),control:CGPoint(x:792,y:244))
    folder.addLine(to:CGPoint(x:282,y:244));folder.addQuadCurve(to:CGPoint(x:223,y:292),control:CGPoint(x:232,y:244))
    folder.addLine(to:CGPoint(x:203,y:447));folder.addQuadCurve(to:CGPoint(x:245,y:497),control:CGPoint(x:197,y:497))
    folder.closeSubpath()
    fill(folder,0xd4fff3,shadow:true)
    gradient(folder,0x64dcc1,0xc9ffec)
    fill(rounded(429,321,166,25,12),0x198f83)
    let output = CGImageDestinationCreateWithURL(URL(fileURLWithPath:filename) as CFURL,"public.png" as CFString,1,nil)!
    CGImageDestinationAddImage(output,c.makeImage()!,nil)
    precondition(CGImageDestinationFinalize(output))
}
for n in [16,32,128,256,512] {
    let path = "target/Fotos.iconset/icon_\(n)x\(n)"
    draw(n,to: path + ".png")
    draw(n*2,to: path + "@2x.png")
}
