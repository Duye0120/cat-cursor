import Cocoa

enum AnchorUpdateStatus {
    case none
    case valid
    case lostInvalid
    case lostOccluded
    case lostDetached
    case lostFlung
    case poppedUp
    case crushedFlat
}

struct VisibleWindowInfo {
    let id: CGWindowID
    let ownerPid: pid_t
    let cocoaRect: CGRect
    let alpha: CGFloat
}

struct AnchorUpdateResult {
    let status: AnchorUpdateStatus
    let windowRect: CGRect
    let workArea: NSRect
    let targetX: CGFloat
    let targetY: CGFloat
    let minX: CGFloat
    let maxX: CGFloat
    let deltaX: CGFloat
    let deltaY: CGFloat
    let winVx: CGFloat
    let winVy: CGFloat
    let flingVx: CGFloat
    let flingVy: CGFloat
    let squeezeRatio: CGFloat

    static let none = AnchorUpdateResult(
        status: .none,
        windowRect: .zero,
        workArea: .zero,
        targetX: 0,
        targetY: 0,
        minX: 0,
        maxX: 0,
        deltaX: 0,
        deltaY: 0,
        winVx: 0,
        winVy: 0,
        flingVx: 0,
        flingVy: 0,
        squeezeRatio: 0
    )
}

final class WindowAnchorTracker {
    // 拖动脱钩速度阈值 (pt/s) — 中速拖走踩空
    static let detachSpeedThreshold: CGFloat = 900
    // 猛甩触发抛物线报复彩蛋阈值 (pt/s)
    static let flingSpeedThreshold: CGFloat = 1650
    // 短窗净拖动位移防抖门槛 (pt)
    static let flingMinNetDragPt: CGFloat = 60
    // 猛甩彩蛋冷却秒数（冷却期内降级为普通踩空）
    static let flingCooldownSeconds: CGFloat = 14.0
    // 单帧瞬移/分屏对齐脱钩保护 (pt)
    static let detachInstantJumpPt: CGFloat = 110
    // 窗口向上顶弹速度阈值 (pt/s) 与最小净位移防抖 (pt)
    static let popUpSpeedThreshold: CGFloat = 520
    static let popUpMinNetDragPt: CGFloat = 18
    // 顶边垂直空间三档分级（仅已停靠窗口 update 生效）
    static let headroomNormal: CGFloat = 68
    static let headroomCrushLine: CGFloat = 22

    private(set) var hasAnchor: Bool = false
    private(set) var windowID: CGWindowID? = nil
    private(set) var currentRect: CGRect = .zero
    private(set) var prevRect: CGRect = .zero
    private(set) var anchorOffsetX: CGFloat = 0
    private(set) var winVx: CGFloat = 0
    private(set) var winVy: CGFloat = 0
    private(set) var workArea: NSRect = .zero
    private(set) var framesTracked: Int = 0
    private var recentDeltas: [(dx: CGFloat, dy: CGFloat, dt: CGFloat)] = []
    private var highSpeedHoldTime: CGFloat = 0

    static func queryVisibleWindows(ownPid: pid_t, primaryHeight: CGFloat) -> [VisibleWindowInfo] {
        guard let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] else {
            return []
        }

        var result: [VisibleWindowInfo] = []
        result.reserveCapacity(list.count)

        for info in list {
            guard let ownerNum = info[kCGWindowOwnerPID as String] as? NSNumber else { continue }
            let owner = pid_t(ownerNum.int32Value)
            guard owner != ownPid else { continue }

            guard let layerNum = info[kCGWindowLayer as String] as? NSNumber,
                  layerNum.intValue == 0 else { continue }

            let alphaVal = CGFloat((info[kCGWindowAlpha as String] as? NSNumber)?.doubleValue ?? 1.0)
            // Raise threshold slightly to skip faint transparent shadow/helper overlays
            guard alphaVal > 0.15 else { continue }

            guard let winNum = info[kCGWindowNumber as String] as? NSNumber else { continue }
            let winID = CGWindowID(winNum.uint32Value)

            guard let rawBounds = info[kCGWindowBounds as String] as? NSDictionary,
                  let bounds = CGRect(dictionaryRepresentation: rawBounds) else { continue }

            let bw = bounds.width
            let bh = bounds.height
            guard bw >= 80 && bh >= 60 else { continue }

            let bx = bounds.origin.x
            let by = bounds.origin.y
            let cocoaBottom = primaryHeight - (by + bh)
            let cocoaRect = CGRect(x: bx, y: cocoaBottom, width: bw, height: bh)

            result.append(VisibleWindowInfo(
                id: winID,
                ownerPid: owner,
                cocoaRect: cocoaRect,
                alpha: alphaVal
            ))
        }

        return result
    }

    static func isTopEdgeStripOccluded(
        catX: CGFloat,
        cocoaTop: CGFloat,
        footHalfW: CGFloat,
        occluders: [VisibleWindowInfo]
    ) -> Bool {
        guard footHalfW > 0, !occluders.isEmpty else { return false }

        let stripMinY = cocoaTop - 10
        let stripMaxY = cocoaTop + 12
        let stripMinX = catX - footHalfW
        let stripMaxX = catX + footHalfW
        var intervals: [(CGFloat, CGFloat)] = []

        for occ in occluders {
            let r = occ.cocoaRect
            if r.maxY >= stripMinY && r.minY <= stripMaxY {
                if r.minX <= catX && r.maxX >= catX {
                    return true
                }
                let left = max(stripMinX, r.minX)
                let right = min(stripMaxX, r.maxX)
                if right > left {
                    intervals.append((left, right))
                }
            }
        }

        guard !intervals.isEmpty else { return false }
        intervals.sort { $0.0 < $1.0 }

        var totalOccluded: CGFloat = 0
        var curStart = intervals[0].0
        var curEnd = intervals[0].1
        for seg in intervals.dropFirst() {
            if seg.0 <= curEnd {
                curEnd = max(curEnd, seg.1)
            } else {
                totalOccluded += (curEnd - curStart)
                curStart = seg.0
                curEnd = seg.1
            }
        }
        totalOccluded += (curEnd - curStart)

        return totalOccluded > (footHalfW * 2 * 0.5)
    }

    static func findDropLedgeBelow(
        x: CGFloat,
        y: CGFloat,
        work: NSRect,
        scale: CGFloat,
        ownPid: pid_t,
        primaryHeight: CGFloat,
        excludeWindowID: CGWindowID?
    ) -> (CGFloat, CGWindowID?, CGRect?) {
        let floorY = work.minY + 34 * scale
        var bestY = floorY
        var bestWinID: CGWindowID? = nil
        var bestRect: CGRect? = nil
        let catTopClearance: CGFloat = 58 * scale
        let visibleWindows = queryVisibleWindows(ownPid: ownPid, primaryHeight: primaryHeight)

        for (idx, w) in visibleWindows.enumerated() {
            if let exclude = excludeWindowID, w.id == exclude {
                continue
            }
            let r = w.cocoaRect
            guard r.width >= 220 && r.height >= 120 else { continue }
            guard x >= r.minX + 26 * scale && x <= r.maxX - 26 * scale else { continue }

            let cocoaTop = r.maxY
            guard cocoaTop <= work.maxY - (catTopClearance + 6) && cocoaTop >= work.minY + 60 * scale else { continue }

            let ledgeY = cocoaTop + 16 * scale
            if ledgeY <= y + 12 * scale && ledgeY > bestY {
                let higherWindows = Array(visibleWindows[..<idx])
                if !isTopEdgeStripOccluded(catX: x, cocoaTop: cocoaTop, footHalfW: 24 * scale, occluders: higherWindows) {
                    bestY = ledgeY
                    bestWinID = w.id
                    bestRect = r
                }
            }
        }

        if let winID = bestWinID, let rect = bestRect {
            return (bestY, winID, rect)
        }
        return (floorY, nil, nil)
    }

    static func computeHorizontalBounds(rect: CGRect, workArea: NSRect, scale: CGFloat) -> (minX: CGFloat, maxX: CGFloat) {
        let catHalfW: CGFloat = 38 * scale
        let leftPad = min(110 * scale, rect.width * 0.30)
        let rightPad = min(56 * scale, rect.width * 0.18)
        let minX = max(workArea.minX + catHalfW + 8, rect.minX + leftPad)
        let maxX = min(workArea.maxX - catHalfW - 8, rect.maxX - rightPad)
        return (minX, maxX)
    }

    static func findMagneticCarryLedge(
        catX: CGFloat,
        catY: CGFloat,
        scale: CGFloat,
        ownPid: pid_t,
        primaryHeight: CGFloat,
        screenWorkAreaForPoint: (NSPoint) -> NSRect
    ) -> (windowID: CGWindowID, rect: CGRect, snapX: CGFloat, ledgeY: CGFloat, workArea: NSRect)? {
        let catTopClearance: CGFloat = 58 * scale
        let visibleWindows = queryVisibleWindows(ownPid: ownPid, primaryHeight: primaryHeight)

        var best: (windowID: CGWindowID, rect: CGRect, snapX: CGFloat, ledgeY: CGFloat, workArea: NSRect)? = nil
        var bestDy: CGFloat = .greatestFiniteMagnitude

        for (idx, w) in visibleWindows.enumerated() {
            let r = w.cocoaRect
            guard r.width >= 220 && r.height >= 120 else { continue }
            guard catX >= r.minX && catX <= r.maxX else { continue }

            let wWork = screenWorkAreaForPoint(NSPoint(x: catX, y: r.maxY))
            let cocoaTop = r.maxY
            guard cocoaTop <= wWork.maxY - (catTopClearance + 6) && cocoaTop >= wWork.minY + 54 * scale else { continue }

            let ledgeY = cocoaTop + 16 * scale
            // Vertical magnetic band in AppKit y-up: [ledgeY - 42*scale, ledgeY + 50*scale]
            guard catY <= ledgeY + 50 * scale && catY >= ledgeY - 42 * scale else { continue }

            let (minX, maxX) = computeHorizontalBounds(rect: r, workArea: wWork, scale: scale)
            guard maxX > minX + 12 else { continue }
            let snapX = max(minX, min(maxX, catX))

            let higherWindows = Array(visibleWindows[..<idx])
            guard !isTopEdgeStripOccluded(catX: snapX, cocoaTop: cocoaTop, footHalfW: 24 * scale, occluders: higherWindows) else {
                continue
            }

            let dy = abs(catY - ledgeY)
            if dy < bestDy {
                bestDy = dy
                best = (windowID: w.id, rect: r, snapX: snapX, ledgeY: ledgeY, workArea: wWork)
            }
        }

        return best
    }

    func attach(windowID: CGWindowID, rect: CGRect, initialCatX: CGFloat, scale: CGFloat, workArea: NSRect) {
        let (minX, maxX) = Self.computeHorizontalBounds(rect: rect, workArea: workArea, scale: scale)
        let clampedX: CGFloat
        if maxX >= minX {
            clampedX = max(minX, min(maxX, initialCatX))
        } else {
            clampedX = max(rect.minX, min(rect.maxX, initialCatX))
        }

        hasAnchor = true
        self.windowID = windowID
        currentRect = rect
        prevRect = rect
        anchorOffsetX = clampedX - rect.minX
        winVx = 0
        winVy = 0
        self.workArea = workArea
        framesTracked = 0
        recentDeltas.removeAll(keepingCapacity: true)
        highSpeedHoldTime = 0
    }

    func detach() {
        hasAnchor = false
        windowID = nil
        currentRect = .zero
        prevRect = .zero
        anchorOffsetX = 0
        winVx = 0
        winVy = 0
        workArea = .zero
        framesTracked = 0
        recentDeltas.removeAll(keepingCapacity: true)
        highSpeedHoldTime = 0
    }

    func syncOffsetFromCatX(_ catX: CGFloat) {
        guard hasAnchor else { return }
        anchorOffsetX = max(0, min(currentRect.width, catX - currentRect.minX))
    }

    func update(
        dt: CGFloat,
        currentCatX: CGFloat,
        scale: CGFloat,
        ownPid: pid_t,
        primaryHeight: CGFloat,
        screenWorkAreaForPoint: (NSPoint) -> NSRect
    ) -> AnchorUpdateResult {
        guard hasAnchor, let trackedID = windowID else {
            return .none
        }

        let visibleWindows = Self.queryVisibleWindows(ownPid: ownPid, primaryHeight: primaryHeight)
        var occluders: [VisibleWindowInfo] = []
        var found: VisibleWindowInfo? = nil

        for w in visibleWindows {
            if w.id == trackedID {
                found = w
                break
            }
            occluders.append(w)
        }

        guard let win = found else {
            return AnchorUpdateResult(
                status: .lostInvalid,
                windowRect: currentRect,
                workArea: workArea,
                targetX: currentCatX,
                targetY: currentRect.maxY + 16 * scale,
                minX: 0,
                maxX: 0,
                deltaX: 0,
                deltaY: 0,
                winVx: winVx,
                winVy: winVy,
                flingVx: 0,
                flingVy: 0,
                squeezeRatio: 0
            )
        }

        let rect = win.cocoaRect
        guard rect.width >= 220 && rect.height >= 120 else {
            return AnchorUpdateResult(
                status: .lostInvalid,
                windowRect: rect,
                workArea: workArea,
                targetX: currentCatX,
                targetY: rect.maxY + 16 * scale,
                minX: 0,
                maxX: 0,
                deltaX: 0,
                deltaY: 0,
                winVx: winVx,
                winVy: winVy,
                flingVx: 0,
                flingVy: 0,
                squeezeRatio: 0
            )
        }

        let safeDt = max(0.001, dt)
        let dx = rect.minX - prevRect.minX
        let dy = rect.maxY - prevRect.maxY
        let instVx = dx / safeDt
        let instVy = dy / safeDt
        let velBlend = 1 - exp(-18 * safeDt)
        if framesTracked == 0 {
            winVx = instVx
            winVy = instVy
        } else {
            winVx += (instVx - winVx) * velBlend
            winVy += (instVy - winVy) * velBlend
            recentDeltas.append((dx: dx, dy: dy, dt: safeDt))
            if recentDeltas.count > 4 {
                recentDeltas.removeFirst(recentDeltas.count - 4)
            }
            var totalDt: CGFloat = recentDeltas.reduce(0) { $0 + $1.dt }
            while recentDeltas.count > 1 && totalDt > 0.095 {
                totalDt -= recentDeltas.removeFirst().dt
            }
        }
        prevRect = rect
        currentRect = rect

        let anchorPt = NSPoint(x: rect.minX + anchorOffsetX, y: rect.maxY)
        let winWorkArea = screenWorkAreaForPoint(anchorPt)
        workArea = winWorkArea

        let targetY = rect.maxY + 16 * scale
        let (minX, maxX) = Self.computeHorizontalBounds(rect: rect, workArea: winWorkArea, scale: scale)

        if rect.maxY < winWorkArea.minY + 54 * scale {
            return AnchorUpdateResult(
                status: .lostInvalid,
                windowRect: rect,
                workArea: winWorkArea,
                targetX: currentCatX,
                targetY: targetY,
                minX: 0,
                maxX: 0,
                deltaX: dx,
                deltaY: dy,
                winVx: winVx,
                winVy: winVy,
                flingVx: 0,
                flingVy: 0,
                squeezeRatio: 0
            )
        }

        if maxX <= minX + 12 {
            return AnchorUpdateResult(
                status: .lostInvalid,
                windowRect: rect,
                workArea: winWorkArea,
                targetX: currentCatX,
                targetY: targetY,
                minX: minX,
                maxX: maxX,
                deltaX: dx,
                deltaY: dy,
                winVx: winVx,
                winVy: winVy,
                flingVx: 0,
                flingVy: 0,
                squeezeRatio: 0
            )
        }

        let targetX = max(minX, min(maxX, rect.minX + anchorOffsetX))
        anchorOffsetX = targetX - rect.minX

        // Three-tier top headroom classification in AppKit y-up (active only for attached updates)
        let gap = winWorkArea.maxY - rect.maxY
        if gap < Self.headroomCrushLine * scale {
            highSpeedHoldTime = 0
            if Self.isTopEdgeStripOccluded(catX: targetX, cocoaTop: rect.maxY, footHalfW: 24 * scale, occluders: occluders) {
                return AnchorUpdateResult(
                    status: .lostOccluded,
                    windowRect: rect,
                    workArea: winWorkArea,
                    targetX: targetX,
                    targetY: targetY,
                    minX: minX,
                    maxX: maxX,
                    deltaX: dx,
                    deltaY: dy,
                    winVx: winVx,
                    winVy: winVy,
                    flingVx: 0,
                    flingVy: 0,
                    squeezeRatio: 0
                )
            }
            return AnchorUpdateResult(
                status: .crushedFlat,
                windowRect: rect,
                workArea: winWorkArea,
                targetX: targetX,
                targetY: targetY,
                minX: minX,
                maxX: maxX,
                deltaX: dx,
                deltaY: dy,
                winVx: winVx,
                winVy: winVy,
                flingVx: 0,
                flingVy: 0,
                squeezeRatio: 1.0
            )
        }

        let squeezeRatio: CGFloat
        if gap < Self.headroomNormal * scale {
            squeezeRatio = min(1.0, max(0.0, (Self.headroomNormal * scale - gap) / max(1.0, (Self.headroomNormal - Self.headroomCrushLine) * scale)))
        } else {
            squeezeRatio = 0.0
        }

        // Check fling / upward pop-up when window is alive and tracked
        let instSpeed = hypot(instVx, instVy)
        let smoothSpeed = hypot(winVx, winVy)
        var netDrag: CGFloat = 0
        var avgSpeed: CGFloat = 0
        var peakFrameSpeed: CGFloat = 0
        var movedSamples = 0
        var isPureDownwardDrop = false
        var isUpwardLift = false
        if framesTracked >= 1 {
            var sumDx: CGFloat = 0
            var sumDy: CGFloat = 0
            var sumDt: CGFloat = 0
            for s in recentDeltas {
                sumDx += s.dx
                sumDy += s.dy
                sumDt += s.dt
                let segDist = hypot(s.dx, s.dy)
                if segDist >= 2.0 {
                    movedSamples += 1
                }
                let segSpeed = segDist / max(s.dt, 0.001)
                if segSpeed > peakFrameSpeed {
                    peakFrameSpeed = segSpeed
                }
            }
            // AppKit y-up: downward drag has sumDy < 0; upward lift has sumDy > 0 / dy > 0 (~49 deg cone)
            isPureDownwardDrop = (sumDy < 0)
                && (abs(sumDx) < (-sumDy) * 0.45)
                && (currentCatX >= rect.minX + 26 * scale && currentCatX <= rect.maxX - 26 * scale)
            isUpwardLift = (sumDy > 1.5 || dy > 0.5)
                && (abs(sumDx) <= max(abs(sumDy), 1) * 1.15)
                && (currentCatX >= rect.minX - 16 * scale && currentCatX <= rect.maxX + 16 * scale)
            netDrag = hypot(sumDx, sumDy)
            let effDt = max(sumDt, 0.016)
            avgSpeed = netDrag / effDt
            let flingVx = sumDx / effDt
            let flingVy = sumDy / effDt

            if isUpwardLift {
                // Keep window firmly anchored on upward drags; AppDelegate handles local elastic hop
                highSpeedHoldTime = 0
            }

            if !isPureDownwardDrop
                && !isUpwardLift
                && movedSamples >= 2
                && netDrag >= Self.flingMinNetDragPt
                && (avgSpeed >= Self.flingSpeedThreshold || peakFrameSpeed >= Self.flingSpeedThreshold || smoothSpeed >= Self.flingSpeedThreshold) {
                highSpeedHoldTime = 0
                return AnchorUpdateResult(
                    status: .lostFlung,
                    windowRect: rect,
                    workArea: winWorkArea,
                    targetX: targetX,
                    targetY: targetY,
                    minX: minX,
                    maxX: maxX,
                    deltaX: dx,
                    deltaY: dy,
                    winVx: winVx,
                    winVy: winVy,
                    flingVx: flingVx,
                    flingVy: flingVy,
                    squeezeRatio: squeezeRatio
                )
            }
        }

        let instantJump = hypot(dx, dy)
        // Single-frame large horizontal pull-out leaving the cat unsupported detaches immediately without fling debounce
        if framesTracked >= 1 && !isUpwardLift && abs(dx) > Self.detachInstantJumpPt && (currentCatX < rect.minX - 8 * scale || currentCatX > rect.maxX + 8 * scale) {
            highSpeedHoldTime = 0
            return AnchorUpdateResult(
                status: .lostDetached,
                windowRect: rect,
                workArea: winWorkArea,
                targetX: targetX,
                targetY: targetY,
                minX: minX,
                maxX: maxX,
                deltaX: dx,
                deltaY: dy,
                winVx: winVx,
                winVy: winVy,
                flingVx: 0,
                flingVy: 0,
                squeezeRatio: squeezeRatio
            )
        }
        // Use multi-frame average + smoothed speed to avoid false detach on 120Hz ProMotion micro-nudges
        let mediumDetach = (instantJump > Self.detachInstantJumpPt)
            || (movedSamples >= 2 && netDrag >= 32 && avgSpeed > Self.detachSpeedThreshold && smoothSpeed > Self.detachSpeedThreshold * 0.85)
        if framesTracked >= 1 && !isUpwardLift && mediumDetach {
            if !isPureDownwardDrop
                && !isUpwardLift
                && max(instSpeed, peakFrameSpeed) >= Self.flingSpeedThreshold * 0.85
                && (netDrag < Self.flingMinNetDragPt || movedSamples < 2)
                && highSpeedHoldTime < 0.055 {
                highSpeedHoldTime += safeDt
            } else {
                highSpeedHoldTime = 0
                return AnchorUpdateResult(
                    status: .lostDetached,
                    windowRect: rect,
                    workArea: winWorkArea,
                    targetX: targetX,
                    targetY: targetY,
                    minX: minX,
                    maxX: maxX,
                    deltaX: dx,
                    deltaY: dy,
                    winVx: winVx,
                    winVy: winVy,
                    flingVx: 0,
                    flingVy: 0,
                    squeezeRatio: squeezeRatio
                )
            }
        } else {
            highSpeedHoldTime = 0
        }

        if Self.isTopEdgeStripOccluded(catX: targetX, cocoaTop: rect.maxY, footHalfW: 24 * scale, occluders: occluders) {
            return AnchorUpdateResult(
                status: .lostOccluded,
                windowRect: rect,
                workArea: winWorkArea,
                targetX: targetX,
                targetY: targetY,
                minX: minX,
                maxX: maxX,
                deltaX: dx,
                deltaY: dy,
                winVx: winVx,
                winVy: winVy,
                flingVx: 0,
                flingVy: 0,
                squeezeRatio: 0
            )
        }

        framesTracked += 1
        return AnchorUpdateResult(
            status: .valid,
            windowRect: rect,
            workArea: winWorkArea,
            targetX: targetX,
            targetY: targetY,
            minX: minX,
            maxX: maxX,
            deltaX: dx,
            deltaY: dy,
            winVx: winVx,
            winVy: winVy,
            flingVx: 0,
            flingVy: 0,
            squeezeRatio: squeezeRatio
        )
    }
}
