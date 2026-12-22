import CoreGraphics
import Foundation
// keys down 59 | keys up 59 | keys cmd 1 | keys click x y
let a = CommandLine.arguments
let source = CGEventSource(stateID: .hidSystemState)
func key(_ code: Int, _ down: Bool, _ flags: CGEventFlags? = nil) {
  let e = CGEvent(keyboardEventSource: source, virtualKey: CGKeyCode(code), keyDown: down)!
  if let f = flags { e.flags = f }
  e.post(tap: .cghidEventTap)
  usleep(40000)
}
switch a[1] {
case "hold": key(59, true, .maskControl); key(55, true, [.maskControl, .maskCommand])
case "release": key(55, false, .maskControl); key(59, false, [])
case "cmd": key(55, true, .maskCommand); key(Int(a[2])!, true, .maskCommand); key(Int(a[2])!, false, .maskCommand); key(55, false, [])
case "plain": key(Int(a[2])!, true, []); key(Int(a[2])!, false, [])
case "click":
  let p = CGPoint(x: Double(a[2])!, y: Double(a[3])!)
  for (t, wait) in [(CGEventType.mouseMoved, 700000), (.leftMouseDown, 60000), (.leftMouseUp, 100000)] {
    CGEvent(mouseEventSource: source, mouseType: t, mouseCursorPosition: p, mouseButton: .left)!.post(tap: .cghidEventTap)
    usleep(UInt32(wait))
  }
default: exit(1)
}
