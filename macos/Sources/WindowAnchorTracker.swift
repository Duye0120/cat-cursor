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

final class SharedWindowSnapshotCache {
    static let defaultTTL: CFTimeInterval = 0.060

    private let refreshQueue = DispatchQueue(label: "com.duye0120.catcursor.windowSnapshot", qos: .utility)
    private let lock = NSLock()
    private var cachedWindows: [VisibleWindowInfo] = []
    private var _lastRefreshTime: CFTimeInterval = -1
    private var hasCachedSnapshot: Bool = false
    private var lastFrontPid: pid_t = 0
    private var cachedIgnorePid: pid_t = 0
    private var lastPrimaryHeight: CGFloat = 0
    private var isRefreshing: Bool = false
    private var generation: UInt64 = 0
    private var _completedVersion: UInt64 = 0
    private var pendingRefresh: (ownPid: pid_t, primaryHeight: CGFloat, frontPid: pid_t)? = nil

    var windows: [VisibleWindowInfo] {
        lock.lock()
        let copy = cachedWindows
        lock.unlock()
        return copy
    }

    var lastRefreshTime: CFTimeInterval {
        lock.lock()
        let ts = _lastRefreshTime
        lock.unlock()
        return ts
    }

    var completedVersion: UInt64 {
        lock.lock()
        let ver = _completedVersion
        lock.unlock()
        return ver
    }

    var isRefreshInFlight: Bool {
        lock.lock()
        let busy = isRefreshing
        lock.unlock()
        return busy
    }

    init() {
        let ownPid = ProcessInfo.processInfo.processIdentifier
        let primaryH: CGFloat
        if Thread.isMainThread {
            let scr = NSScreen.screens.first(where: { $0.frame.origin == .zero })
                ?? NSScreen.main
                ?? NSScreen.screens.first
            primaryH = scr?.frame.height ?? 900
        } else {
            primaryH = 900
        }
        let frontPid: pid_t = Thread.isMainThread
            ? (NSWorkspace.shared.frontmostApplication?.processIdentifier ?? 0)
            : 0
        lock.lock()
        isRefreshing = true
        let gen = generation
        lock.unlock()
        dispatchAsyncRefresh(ownPid: ownPid, primaryHeight: primaryH, frontPid: frontPid, gen: gen)
    }

    /// Always returns the current immutable snapshot in O(1) on the caller thread.
    /// Never invokes full-desktop CGWindowListCopyWindowInfo synchronously.
    func getWindows(now: CFTimeInterval, ownPid: pid_t, primaryHeight: CGFloat, force: Bool = false) -> [VisibleWindowInfo] {
        let frontPid: pid_t = Thread.isMainThread
            ? (NSWorkspace.shared.frontmostApplication?.processIdentifier ?? 0)
            : lastFrontPidSnapshot()

        var snapshot: [VisibleWindowInfo] = []
        var shouldRefresh = false
        var gen: UInt64 = 0

        lock.lock()
        snapshot = cachedWindows
        let expired = !hasCachedSnapshot || _lastRefreshTime < 0 || (now - _lastRefreshTime) >= Self.defaultTTL
        let keyChanged = (frontPid != lastFrontPid)
            || (ownPid != cachedIgnorePid)
            || (abs(primaryHeight - lastPrimaryHeight) >= 0.5)
        if force || expired || keyChanged {
            if !isRefreshing {
                isRefreshing = true
                shouldRefresh = true
                gen = generation
            } else {
                pendingRefresh = (ownPid: ownPid, primaryHeight: primaryHeight, frontPid: frontPid)
            }
        }
        lock.unlock()

        if shouldRefresh {
            dispatchAsyncRefresh(ownPid: ownPid, primaryHeight: primaryHeight, frontPid: frontPid, gen: gen)
        }
        return snapshot
    }

    private func lastFrontPidSnapshot() -> pid_t {
        lock.lock()
        let pid = lastFrontPid
        lock.unlock()
        return pid
    }

    private func dispatchAsyncRefresh(ownPid: pid_t, primaryHeight: CGFloat, frontPid: pid_t, gen: UInt64) {
        refreshQueue.async { [weak self] in
            let fresh = WindowAnchorTracker.queryVisibleWindows(ownPid: ownPid, primaryHeight: primaryHeight)
            let completedAt = CACurrentMediaTime()
            guard let self = self else { return }

            var followUp: (ownPid: pid_t, primaryHeight: CGFloat, frontPid: pid_t, gen: UInt64)? = nil
            self.lock.lock()
            if self.generation == gen {
                self.cachedWindows = fresh
                self.hasCachedSnapshot = true
                self._lastRefreshTime = completedAt
                self.lastFrontPid = frontPid
                self.cachedIgnorePid = ownPid
                self.lastPrimaryHeight = primaryHeight
                self._completedVersion &+= 1
            }
            if let next = self.pendingRefresh {
                self.pendingRefresh = nil
                self.isRefreshing = true
                followUp = (ownPid: next.ownPid, primaryHeight: next.primaryHeight, frontPid: next.frontPid, gen: self.generation)
            } else {
                self.isRefreshing = false
            }
            self.lock.unlock()

            if let next = followUp {
                self.dispatchAsyncRefresh(ownPid: next.ownPid, primaryHeight: next.primaryHeight, frontPid: next.frontPid, gen: next.gen)
            }
        }
    }

    func refreshSingleWindowBounds(windowID: CGWindowID, primaryHeight: CGFloat) -> CGRect? {
        guard let list = CGWindowListCopyWindowInfo([.optionIncludingWindow], windowID) as? [[String: Any]],
              let info = list.first else {
            return nil
        }
        guard (info[kCGWindowIsOnscreen as String] as? NSNumber)?.boolValue == true else {
            return nil
        }
        if let layerNum = info[kCGWindowLayer as String] as? NSNumber, layerNum.intValue != 0 {
            return nil
        }
        let alphaVal = CGFloat((info[kCGWindowAlpha as String] as? NSNumber)?.doubleValue ?? 1.0)
        guard alphaVal > 0.15 else { return nil }
        guard let rawBounds = info[kCGWindowBounds as String] as? NSDictionary,
              let bounds = CGRect(dictionaryRepresentation: rawBounds) else {
            return nil
        }
        let bw = bounds.width
        let bh = bounds.height
        guard bw >= 80 && bh >= 60 else { return nil }
        let cocoaBottom = primaryHeight - (bounds.origin.y + bh)
        return CGRect(x: bounds.origin.x, y: cocoaBottom, width: bw, height: bh)
    }

    func invalidate() {
        lock.lock()
        _lastRefreshTime = -1
        hasCachedSnapshot = false
        generation &+= 1
        lock.unlock()
    }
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
    private var pendingOcclusionVersion: UInt64? = nil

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
        excludeWindowID: CGWindowID?,
        cachedWindows: [VisibleWindowInfo]? = nil
    ) -> (CGFloat, CGWindowID?, CGRect?) {
        let floorY = work.minY + 34 * scale
        var bestY = floorY
        var bestWinID: CGWindowID? = nil
        var bestRect: CGRect? = nil
        let catTopClearance: CGFloat = 58 * scale
        let visibleWindows = cachedWindows ?? queryVisibleWindows(ownPid: ownPid, primaryHeight: primaryHeight)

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
        cachedWindows: [VisibleWindowInfo]? = nil,
        screenWorkAreaForPoint: (NSPoint) -> NSRect
    ) -> (windowID: CGWindowID, rect: CGRect, snapX: CGFloat, ledgeY: CGFloat, workArea: NSRect)? {
        let catTopClearance: CGFloat = 58 * scale
        let visibleWindows = cachedWindows ?? queryVisibleWindows(ownPid: ownPid, primaryHeight: primaryHeight)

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
        pendingOcclusionVersion = nil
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
        pendingOcclusionVersion = nil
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
        cachedWindows: [VisibleWindowInfo]? = nil,
        snapshotCache: SharedWindowSnapshotCache? = nil,
        screenWorkAreaForPoint: (NSPoint) -> NSRect
    ) -> AnchorUpdateResult {
        guard hasAnchor, let trackedID = windowID else {
            return .none
        }

        let liveRect: CGRect? = snapshotCache?.refreshSingleWindowBounds(windowID: trackedID, primaryHeight: primaryHeight)
        if snapshotCache != nil && liveRect == nil {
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

        let now = CACurrentMediaTime()
        var visibleWindows = cachedWindows
            ?? snapshotCache?.getWindows(now: now, ownPid: ownPid, primaryHeight: primaryHeight)
            ?? Self.queryVisibleWindows(ownPid: ownPid, primaryHeight: primaryHeight)
        var occluders: [VisibleWindowInfo] = []
        var found: VisibleWindowInfo? = nil

        for w in visibleWindows {
            if w.id == trackedID {
                found = w
                break
            }
            occluders.append(w)
        }

        if found == nil, let cache = snapshotCache {
            visibleWindows = cache.getWindows(now: now, ownPid: ownPid, primaryHeight: primaryHeight, force: true)
            occluders.removeAll(keepingCapacity: true)
            for w in visibleWindows {
                if w.id == trackedID {
                    found = w
                    break
                }
                occluders.append(w)
            }
        }

        // Single-window liveRect is authoritative: if the async full-desktop snapshot hasn't
        // caught up yet (e.g. during rapid drag/throw), keep tracking smoothly without false drops.
        let rect: CGRect
        if let win = found {
            rect = liveRect ?? win.cocoaRect
        } else if let lr = liveRect {
            rect = lr
            occluders.removeAll(keepingCapacity: true)
        } else {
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

        func confirmOccluded() -> Bool {
            guard Self.isTopEdgeStripOccluded(catX: targetX, cocoaTop: rect.maxY, footHalfW: 24 * scale, occluders: occluders) else {
                pendingOcclusionVersion = nil
                return false
            }
            if let cache = snapshotCache {
                let currentVer = cache.completedVersion
                if let waitVer = pendingOcclusionVersion {
                    if currentVer == waitVer {
                        // Background refresh has not completed yet; avoid re-dispatching force refresh.
                        return false
                    }
                    // Fresh snapshot landed and top edge strip is still occluded.
                    pendingOcclusionVersion = nil
                    return true
                }
                pendingOcclusionVersion = currentVer
                _ = cache.getWindows(now: now, ownPid: ownPid, primaryHeight: primaryHeight, force: true)
                return false
            }
            return true
        }

        // Three-tier top headroom classification in AppKit y-up (active only for attached updates)
        let gap = winWorkArea.maxY - rect.maxY
        if gap < Self.headroomCrushLine * scale {
            highSpeedHoldTime = 0
            if confirmOccluded() {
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

        if confirmOccluded() {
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
