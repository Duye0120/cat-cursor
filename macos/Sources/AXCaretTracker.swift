import Cocoa
import ApplicationServices
import QuartzCore

final class AXCaretTracker {
    private let queue = DispatchQueue(label: "com.catcursor.axcaret", qos: .utility)
    private let lock = NSLock()

    private var hasCaret: Bool = false
    private var caretX: CGFloat = 0
    private var caretY: CGFloat = 0
    private var caretStamp: TimeInterval = -999
    private var activeUntil: TimeInterval = 0
    private var cachedPrimaryHeight: CGFloat = 900
    private var probeScheduled: Bool = false

    func notifyKeystroke(primaryScreenHeight: CGFloat) {
        let now = CACurrentMediaTime()
        var shouldSchedule = false

        lock.lock()
        activeUntil = now + 6.5
        if primaryScreenHeight.isFinite && primaryScreenHeight > 0 {
            cachedPrimaryHeight = primaryScreenHeight
        }
        if !probeScheduled {
            probeScheduled = true
            shouldSchedule = true
        }
        lock.unlock()

        if shouldSchedule {
            queue.asyncAfter(deadline: .now() + 0.018) { [weak self] in
                self?.runProbeOnQueue()
            }
        }
    }

    func clearCaret() {
        lock.lock()
        hasCaret = false
        caretX = 0
        caretY = 0
        caretStamp = -999
        activeUntil = 0
        lock.unlock()
    }

    func tryGetCaret() -> (x: CGFloat, y: CGFloat, ageSec: Double)? {
        let now = CACurrentMediaTime()
        lock.lock()
        let valid = hasCaret
        let x = caretX
        let y = caretY
        let stamp = caretStamp
        lock.unlock()

        guard valid else { return nil }
        let age = now - stamp
        guard age >= 0 && age <= 9.0 else { return nil }
        return (x, y, age)
    }

    private func runProbeOnQueue() {
        let now = CACurrentMediaTime()
        lock.lock()
        probeScheduled = false
        let until = activeUntil
        let primaryHeight = cachedPrimaryHeight
        lock.unlock()

        guard now <= until else { return }
        guard let pos = Self.probeCaret(primaryHeight: primaryHeight) else { return }

        let writeStamp = CACurrentMediaTime()
        lock.lock()
        // Guard against stale async probe results returning after clearCaret()
        if writeStamp <= activeUntil {
            hasCaret = true
            caretX = pos.x
            caretY = pos.y
            caretStamp = writeStamp
        }
        lock.unlock()
    }

    private static func copyBounds(for rangeVal: AXValue, on element: AXUIElement) -> CGRect? {
        var boundsRef: CFTypeRef?
        let err = AXUIElementCopyParameterizedAttributeValue(
            element,
            kAXBoundsForRangeParameterizedAttribute as CFString,
            rangeVal,
            &boundsRef
        )
        guard err == .success,
              let boundsRaw = boundsRef,
              CFGetTypeID(boundsRaw) == AXValueGetTypeID() else {
            return nil
        }
        let boundsVal = boundsRaw as! AXValue
        guard AXValueGetType(boundsVal) == .cgRect else { return nil }
        var cgRect = CGRect.zero
        guard AXValueGetValue(boundsVal, .cgRect, &cgRect) else { return nil }
        return cgRect
    }

    private static func probeCaret(primaryHeight: CGFloat) -> (x: CGFloat, y: CGFloat)? {
        guard AXIsProcessTrusted() else { return nil }

        let systemWide = AXUIElementCreateSystemWide()
        var focusedRef: CFTypeRef?
        let focusedErr = AXUIElementCopyAttributeValue(
            systemWide,
            kAXFocusedUIElementAttribute as CFString,
            &focusedRef
        )
        guard focusedErr == .success,
              let focusedRaw = focusedRef,
              CFGetTypeID(focusedRaw) == AXUIElementGetTypeID() else {
            return nil
        }
        let focusedEl = focusedRaw as! AXUIElement

        var rangeRef: CFTypeRef?
        let rangeErr = AXUIElementCopyAttributeValue(
            focusedEl,
            kAXSelectedTextRangeAttribute as CFString,
            &rangeRef
        )
        guard rangeErr == .success,
              let rangeRaw = rangeRef,
              CFGetTypeID(rangeRaw) == AXValueGetTypeID() else {
            return nil
        }
        let rangeVal = rangeRaw as! AXValue

        var rect = copyBounds(for: rangeVal, on: focusedEl)
        var useRightEdge = (rect != nil && rect!.width > 4)

        if rect == nil || rect!.isNull || rect!.isInfinite || rect!.height < 6 || rect!.height > 180 {
            // Fallback for collapsed carets (Electron / Chrome / WebView): query previous 1 char and use maxX
            var cfRange = CFRange(location: 0, length: 0)
            if AXValueGetType(rangeVal) == .cfRange,
               AXValueGetValue(rangeVal, .cfRange, &cfRange),
               cfRange.location > 0 {
                var prevRange = CFRange(location: cfRange.location - 1, length: 1)
                if let prevRangeVal = AXValueCreate(.cfRange, &prevRange),
                   let prevRect = copyBounds(for: prevRangeVal, on: focusedEl),
                   !prevRect.isNull,
                   !prevRect.isInfinite,
                   prevRect.height >= 6,
                   prevRect.height <= 180 {
                    rect = prevRect
                    useRightEdge = true
                }
            }
        }

        guard let cgRect = rect,
              !cgRect.isNull,
              !cgRect.isInfinite,
              cgRect.height >= 6,
              cgRect.height <= 180 else {
            return nil
        }

        let cocoaX = (useRightEdge || cgRect.width > 4) ? cgRect.maxX : cgRect.midX
        let cocoaY = primaryHeight - (cgRect.origin.y + cgRect.height * 0.5)
        guard cocoaX.isFinite,
              cocoaY.isFinite,
              !(abs(cocoaX) < 0.01 && abs(cocoaY) < 0.01) else {
            return nil
        }

        return (cocoaX, cocoaY)
    }
}
