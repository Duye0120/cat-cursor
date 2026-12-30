import Cocoa
import SwiftUI

// =========================================================================
// Native macOS SwiftUI Settings Panel (macOS 11.0+, Zero Dependencies)
// Clean modern neutral studio aesthetic matching Windows SettingsForm
// with live supersampled 3D cat showcase stage previews
// =========================================================================

final class SettingsStateModel: ObservableObject {
    @Published var isChinese: Bool = true
    @Published var skin: CatSkin = .siamese
    @Published var isUsingCustomSkin: Bool = false
    @Published var activeCustomSkinName: String? = nil
    @Published var activeCustomSkinFrame: CGImage? = nil
    @Published var discoveredSkins: [CustomSkinEntry] = []
    @Published var accessory: CatAccessory = .none
    @Published var scale: Double = 0.78
    @Published var personality: CatPersonality = .curious
    @Published var followMode: FollowMode = .yarnChase
    @Published var perchEnabled: Bool = true
    @Published var catBedEnabled: Bool = true
    @Published var catBedSkin: CatBedSkin = .cloudCushion
    @Published var catBedLayout: CatBedLayout = .auto
    @Published var unlockedBedSkins: Set<String> = [CatBedSkin.cloudCushion.rawValue]
    @Published var shooEnabled: Bool = true
    @Published var fatigueEnabled: Bool = true
    @Published var keyboardEnabled: Bool = true
    @Published var musicVibeEnabled: Bool = true
    @Published var soundEnabled: Bool = false
    @Published var autoHideFullscreen: Bool = true
    @Published var fullClickThrough: Bool = false
    @Published var autoBigEggsEnabled: Bool = false
    @Published var showBones: Bool = false
    @Published var dualCatEnabled: Bool = false
    @Published var partnerSkinOverride: String? = nil
    @Published var partnerPersonalityOverride: String? = nil
    @Published var partnerAccessory: CatAccessory = .none
    @Published var paused: Bool = false
    @Published var isInSelfPlay: Bool = false
    @Published var isInCornerShoo: Bool = false
    @Published var hasAccessibility: Bool = false
    @Published var hasInputMonitoring: Bool = false
    @Published var updateTag: String? = nil
    @Published var selectedTab: Int = 0
    @Published var fishTreats: Int = 12
    @Published var unlockedAccessories: Set<String> = []
    @Published var treatActive: Bool = false
    @Published var laserActive: Bool = false
    @Published var yarnActive: Bool = false
    @Published var fishTugActive: Bool = false
    @Published var nightGlowMode: String = "auto"
    @Published var weatherMode: String = "off"
    @Published var discoveredEggs: Set<String> = []
    @Published var treatHint: String? = nil
}

struct SettingsActions {
    var selectBuiltInSkin: (CatSkin) -> Void
    var selectCustomSkin: (CustomSkinEntry) -> Void
    var setAccessory: (CatAccessory) -> Void
    var unlockOrSelectAccessory: (CatAccessory, Bool) -> Void
    var feedCatTreat: () -> Void
    var toggleLaser: () -> Void
    var toggleYarnBall: () -> Void
    var toggleFishTug: () -> Void
    var setNightGlowMode: (String) -> Void
    var setWeatherMode: (String) -> Void
    var setScale: (Double, Bool) -> Void
    var setPersonality: (CatPersonality) -> Void
    var setFollowMode: (FollowMode) -> Void
    var setPerchEnabled: (Bool) -> Void
    var setCatBedEnabled: (Bool) -> Void
    var setCatBedLayout: (CatBedLayout) -> Void
    var selectOrUnlockBedSkin: (CatBedSkin) -> Void
    var setShooEnabled: (Bool) -> Void
    var setFatigueEnabled: (Bool) -> Void
    var setKeyboardEnabled: (Bool) -> Void
    var setMusicVibeEnabled: (Bool) -> Void
    var setSoundEnabled: (Bool) -> Void
    var setAutoHideFullscreen: (Bool) -> Void
    var setFullClickThrough: (Bool) -> Void
    var setAutoBigEggsEnabled: (Bool) -> Void
    var setShowBones: (Bool) -> Void
    var setDualCatEnabled: (Bool) -> Void
    var setPartnerSkin: (String?) -> Void
    var setPartnerPersonality: (String?) -> Void
    var setPartnerAccessory: (CatAccessory) -> Void
    var setPaused: (Bool) -> Void
    var setLanguage: (Bool) -> Void
    var toggleStandbyOrShoo: () -> Void
    var importSkin: () -> Void
    var copyAiPrompt: () -> Void
    var openSkinsFolder: () -> Void
    var showAiGuide: () -> Void
    var openAccessibility: () -> Void
    var openInputMonitoringSettings: () -> Void
    var resetPermissions: () -> Void
    var triggerDemoAction: (Int) -> Void
    var checkUpdates: () -> Void
}

private let uiBgCanvas = Color(red: 0.965, green: 0.969, blue: 0.976)
private let uiBgSidebar = Color(red: 0.937, green: 0.945, blue: 0.961)
private let uiBorderHairline = Color(red: 0.886, green: 0.898, blue: 0.925)
private let uiRowDivider = Color(red: 0.933, green: 0.941, blue: 0.961)
private let uiInkPrimary = Color(red: 0.078, green: 0.090, blue: 0.122)
private let uiInkSecondary = Color(red: 0.294, green: 0.333, blue: 0.388)
private let uiInkMuted = Color(red: 0.478, green: 0.514, blue: 0.580)
private let uiAccentInk = Color(red: 0.094, green: 0.106, blue: 0.133)
private let uiAccentAmber = Color(red: 0.851, green: 0.467, blue: 0.024)
private let uiAccentAmberSoft = Color(red: 0.996, green: 0.965, blue: 0.910)
private let uiSurfaceSubtle = Color(red: 0.949, green: 0.957, blue: 0.973)

private enum CatPreviewCache {
    private static let renderer = CatSdfRenderer()
    private static var cache: [String: NSImage] = [:]

    static func preview(skin: CatSkin, accessory: CatAccessory) -> NSImage {
        let key = "\(skin.rawValue)_\(accessory.rawValue)"
        if let hit = cache[key] { return hit }

        let size = 220
        let cs = CGColorSpaceCreateDeviceRGB()
        guard let ctx = CGContext(data: nil, width: size, height: size, bitsPerComponent: 8, bytesPerRow: size * 4, space: cs, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else {
            return NSImage(size: NSSize(width: 120, height: 120))
        }
        let pose = CatRig3D.evaluateClip(state: .sit, stateTime: 0.28, globalTime: 0.28, walkPhase: 0, rollAngleDeg: 0, lookX: 0.14, lookY: 0.04, showMeowBubble: false, volumeScalar: 0.5, typingHand: 0, typingCombo: 0)
        renderer.render(in: ctx, bounds: CGRect(x: 0, y: 0, width: size, height: size), scale: 1.55, skin: skin, pose: pose, baseYawDeg: -18, showBones: false, accessory: accessory)
        guard let fullImg = ctx.makeImage() else {
            return NSImage(size: NSSize(width: 120, height: 120))
        }

        // Tight alpha crop so the 3D cat fills the showcase stage cleanly
        let cropped = cropOpaque(fullImg) ?? fullImg
        let nsImg = NSImage(cgImage: cropped, size: NSSize(width: cropped.width, height: cropped.height))
        cache[key] = nsImg
        return nsImg
    }

    private static func cropOpaque(_ cg: CGImage) -> CGImage? {
        let w = cg.width, h = cg.height
        guard let data = cg.dataProvider?.data, let ptr = CFDataGetBytePtr(data) else { return nil }
        let bpr = cg.bytesPerRow
        var minX = w, minY = h, maxX = 0, maxY = 0
        for y in 0..<h {
            let row = ptr + y * bpr
            for x in 0..<w {
                if row[x * 4 + 3] > 18 {
                    if x < minX { minX = x }
                    if x > maxX { maxX = x }
                    if y < minY { minY = y }
                    if y > maxY { maxY = y }
                }
            }
        }
        guard maxX > minX && maxY > minY else { return nil }
        let pad = 6
        let rx = max(0, minX - pad)
        let ry = max(0, minY - pad)
        let rw = min(w - rx, maxX - minX + 1 + pad * 2)
        let rh = min(h - ry, maxY - minY + 1 + pad * 2)
        return cg.cropping(to: CGRect(x: rx, y: ry, width: rw, height: rh))
    }
}

struct CatSettingsRootView: View {
    @ObservedObject var model: SettingsStateModel
    let actions: SettingsActions

    private func T(_ zh: String, _ en: String) -> String { model.isChinese ? zh : en }

    private var activeAvatarImage: NSImage {
        if model.isUsingCustomSkin, let cg = model.activeCustomSkinFrame {
            return NSImage(cgImage: cg, size: NSSize(width: cg.width, height: cg.height))
        }
        return CatPreviewCache.preview(skin: model.skin, accessory: model.accessory)
    }

    var body: some View {
        HStack(spacing: 0) {
            // Left Sidebar
            VStack(alignment: .leading, spacing: 6) {
                HStack(spacing: 11) {
                    ZStack {
                        RoundedRectangle(cornerRadius: 11.5)
                            .fill(
                                LinearGradient(
                                    gradient: Gradient(colors: [Color.white, Color(red: 0.972, green: 0.980, blue: 0.992)]),
                                    startPoint: .top,
                                    endPoint: .bottom
                                )
                            )
                            .shadow(color: Color.black.opacity(0.07), radius: 3.5, y: 1.5)
                        Image(nsImage: activeAvatarImage)
                            .resizable()
                            .interpolation(.high)
                            .aspectRatio(contentMode: .fit)
                            .padding(4)
                    }
                    .frame(width: 44, height: 44)
                    .overlay(RoundedRectangle(cornerRadius: 11.5).stroke(uiBorderHairline, lineWidth: 1))
                    VStack(alignment: .leading, spacing: 4) {
                        Text("CatCursor")
                            .font(.system(size: 14.5, weight: .bold))
                            .foregroundColor(uiInkPrimary)
                        HStack(spacing: 5) {
                            Text("v\(AppVersion.current)")
                                .font(.system(size: 10, weight: .semibold))
                                .foregroundColor(uiInkSecondary)
                            if model.updateTag != nil {
                                Circle().fill(uiAccentAmber).frame(width: 5.5, height: 5.5)
                            }
                        }
                        .padding(.horizontal, 7)
                        .padding(.vertical, 2)
                        .background(Capsule().fill(uiBorderHairline.opacity(0.85)))
                    }
                }
                .padding(.horizontal, 16)
                .padding(.top, 20)
                .padding(.bottom, 16)

                navRow(0, "sparkles", T("外观与装扮", "Appearance"))
                navRow(1, "heart", T("性格与手感", "Behavior"))
                navRow(2, "slider.horizontal.3", T("互动与系统", "System"))
                navRow(3, "play.circle", T("玩法与关于", "Play & About"))

                Spacer()

                // Bottom companion status card
                Button(action: {
                    if model.isInSelfPlay || model.isInCornerShoo {
                        actions.toggleStandbyOrShoo()
                    } else {
                        actions.setPaused(!model.paused)
                    }
                }) {
                    VStack(alignment: .leading, spacing: 5) {
                        HStack(spacing: 7) {
                            Circle()
                                .fill(model.paused ? uiInkMuted : Color(red: 0.086, green: 0.639, blue: 0.290))
                                .frame(width: 7.5, height: 7.5)
                            Text(activeCatDisplayName)
                                .font(.system(size: 12, weight: .bold))
                                .foregroundColor(uiInkPrimary)
                                .lineLimit(1)
                            Spacer()
                        }
                        Text(activeStatusSubtitle)
                            .font(.system(size: 10.5))
                            .foregroundColor(uiInkMuted)
                            .lineLimit(1)
                    }
                    .padding(.horizontal, 12)
                    .padding(.vertical, 10)
                    .background(
                        RoundedRectangle(cornerRadius: 11)
                            .fill(Color.white.opacity(0.92))
                            .shadow(color: Color.black.opacity(0.05), radius: 4, y: 1.5)
                    )
                    .overlay(RoundedRectangle(cornerRadius: 11).stroke(uiBorderHairline, lineWidth: 1))
                }
                .buttonStyle(PlainButtonStyle())
                .padding(.horizontal, 14)
                .padding(.bottom, 16)
            }
            .frame(width: 204)
            .background(uiBgSidebar)
            .overlay(Rectangle().frame(width: 1).foregroundColor(uiBorderHairline), alignment: .trailing)

            // Right Detail Area
            VStack(alignment: .leading, spacing: 0) {
                VStack(alignment: .leading, spacing: 6) {
                    HStack(alignment: .center, spacing: 12) {
                        VStack(alignment: .leading, spacing: 3) {
                            Text(headerTitle)
                                .font(.system(size: 18, weight: .bold))
                                .foregroundColor(uiInkPrimary)
                            Text(headerSubtitle)
                                .font(.system(size: 11.5))
                                .foregroundColor(uiInkMuted)
                                .lineLimit(1)
                        }
                        Spacer(minLength: 8)
                        HStack(spacing: 6) {
                            HStack(spacing: 4) {
                                Text("🐟")
                                    .font(.system(size: 11.5))
                                Text("\(model.fishTreats)")
                                    .font(.system(size: 11.5, weight: .bold))
                                    .foregroundColor(uiInkPrimary)
                            }
                            .padding(.horizontal, 9)
                            .frame(height: 30)
                            .background(Capsule().fill(Color.white))
                            .overlay(Capsule().stroke(uiBorderHairline, lineWidth: 1))

                            Button(action: { actions.toggleYarnBall() }) {
                                Text(model.yarnActive ? T("⏹ 收球", "⏹ Stop Yarn") : T("🧶 毛线球", "🧶 Yarn"))
                                    .font(.system(size: 11, weight: .semibold))
                                    .foregroundColor(model.yarnActive ? Color(red: 0.78, green: 0.25, blue: 0.24) : uiInkPrimary)
                                    .lineLimit(1)
                                    .padding(.horizontal, 9)
                                    .frame(height: 30)
                                    .background(RoundedRectangle(cornerRadius: 8.5).fill(model.yarnActive ? Color(red: 1.0, green: 0.94, blue: 0.92) : Color.white))
                                    .overlay(RoundedRectangle(cornerRadius: 8.5).stroke(model.yarnActive ? Color(red: 0.92, green: 0.42, blue: 0.36).opacity(0.6) : uiBorderHairline, lineWidth: 1))
                            }
                            .buttonStyle(PlainButtonStyle())

                            Button(action: { actions.toggleFishTug() }) {
                                Text(model.fishTugActive ? T("⏹ 收鱼干", "⏹ Stop Fish") : T("🐟 鱼干", "🐟 Fish"))
                                    .font(.system(size: 11, weight: .semibold))
                                    .foregroundColor(model.fishTugActive ? uiAccentAmber : uiInkPrimary)
                                    .lineLimit(1)
                                    .padding(.horizontal, 9)
                                    .frame(height: 30)
                                    .background(RoundedRectangle(cornerRadius: 8.5).fill(model.fishTugActive ? uiAccentAmberSoft : Color.white))
                                    .overlay(RoundedRectangle(cornerRadius: 8.5).stroke(model.fishTugActive ? uiAccentAmber.opacity(0.55) : uiBorderHairline, lineWidth: 1))
                            }
                            .buttonStyle(PlainButtonStyle())

                            Button(action: { actions.toggleLaser() }) {
                                Text(model.laserActive ? T("⏹ 关激光", "⏹ Stop Laser") : T("🔴 激光笔", "🔴 Laser"))
                                    .font(.system(size: 11, weight: .semibold))
                                    .foregroundColor(model.laserActive ? Color(red: 0.88, green: 0.14, blue: 0.24) : uiInkPrimary)
                                    .lineLimit(1)
                                    .padding(.horizontal, 9)
                                    .frame(height: 30)
                                    .background(RoundedRectangle(cornerRadius: 8.5).fill(model.laserActive ? Color(red: 1.0, green: 0.93, blue: 0.94) : Color.white))
                                    .overlay(RoundedRectangle(cornerRadius: 8.5).stroke(model.laserActive ? Color(red: 0.92, green: 0.30, blue: 0.38).opacity(0.6) : uiBorderHairline, lineWidth: 1))
                            }
                            .buttonStyle(PlainButtonStyle())

                            Button(action: { actions.feedCatTreat() }) {
                                Text(model.treatActive ? T("收起猫条", "Put Away") : T("🍖 喂猫条 (2🐟)", "🍖 Treat (2🐟)"))
                                    .font(.system(size: 11, weight: .semibold))
                                    .foregroundColor(model.treatActive ? uiAccentAmber : .white)
                                    .lineLimit(1)
                                    .padding(.horizontal, 10)
                                    .frame(height: 30)
                                    .background(RoundedRectangle(cornerRadius: 8.5).fill(model.treatActive ? uiAccentAmberSoft : uiAccentInk))
                                    .overlay(RoundedRectangle(cornerRadius: 8.5).stroke(model.treatActive ? uiAccentAmber.opacity(0.45) : uiAccentInk, lineWidth: 1))
                            }
                            .buttonStyle(PlainButtonStyle())
                        }
                    }
                    if let hint = model.treatHint, !hint.isEmpty {
                        Text(hint)
                            .font(.system(size: 11, weight: .medium))
                            .foregroundColor(uiAccentAmber)
                            .padding(.horizontal, 10)
                            .padding(.vertical, 4)
                            .background(RoundedRectangle(cornerRadius: 7).fill(uiAccentAmberSoft))
                    }
                }
                .padding(.horizontal, 26)
                .padding(.top, 16)
                .padding(.bottom, 13)
                .frame(maxWidth: .infinity, alignment: .leading)
                .overlay(Rectangle().frame(height: 1).foregroundColor(uiBorderHairline).padding(.horizontal, 26), alignment: .bottom)

                ScrollView {
                    VStack(alignment: .leading, spacing: 14) {
                        if model.selectedTab == 0 {
                            appearanceTab
                        } else if model.selectedTab == 1 {
                            behaviorTab
                        } else if model.selectedTab == 2 {
                            systemTab
                        } else {
                            playAboutTab
                        }
                    }
                    .padding(.horizontal, 26)
                    .padding(.vertical, 18)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(uiBgCanvas)
        }
        .frame(width: 840, height: 610)
    }

    private var activeCatDisplayName: String {
        if model.isUsingCustomSkin {
            return model.activeCustomSkinName ?? T("自定义皮肤", "Custom Skin")
        }
        return model.skin == .siamese ? T("暹罗猫", "Siamese") : T("黑烟虎斑狸花", "Dark Tabby")
    }

    private var activeStatusSubtitle: String {
        if model.paused { return T("已暂时隐藏 · 点击唤出", "Hidden · Click to show") }
        if model.isInSelfPlay { return T("专注待机中 · 点击召回", "Solo standby · Click to recall") }
        if model.isInCornerShoo { return T("角落打盹中 · 点击召回", "Napping in corner · Click to recall") }
        return T("桌面陪伴中 · 点击隐藏", "Active · Click to hide")
    }

    private var headerTitle: String {
        switch model.selectedTab {
        case 0: return T("外观与装扮", "Appearance & Dress Up")
        case 1: return T("性格与手感", "Personality & Behavior")
        case 2: return T("互动与系统", "Interactions & System")
        default: return T("玩法与关于", "Play & About")
        }
    }

    private var headerSubtitle: String {
        switch model.selectedTab {
        case 0: return T("切换内置 3D 小猫、佩戴实时立体配饰、缩放体型或导入 AI 专属皮肤", "Switch built-in 3D cats, wear live accessories, scale size, or import AI skins")
        case 1: return T("决定小猫的黏人程度、跟随物理手感，以及休息和待机习惯", "Choose personality, cursor follow physics, and perch or standby habits")
        case 2: return T("打字拍爪、音效反馈、双猫陪伴、全屏隐身与权限设置", "Typing paws, audio cues, dual-cat mode, fullscreen hide, and permissions")
        default: return T("随时一键触发全部 3D 动作彩蛋，查看当前版本与更新", "Trigger any 3D cat animation right away or check for new releases")
        }
    }

    private func navRow(_ idx: Int, _ sfSymbol: String, _ title: String) -> some View {
        let active = model.selectedTab == idx
        return Button(action: { model.selectedTab = idx }) {
            HStack(spacing: 10) {
                RoundedRectangle(cornerRadius: 1.5)
                    .fill(active ? uiAccentAmber : Color.clear)
                    .frame(width: 3, height: 16)
                Image(systemName: sfSymbol)
                    .font(.system(size: 13, weight: active ? .semibold : .regular))
                    .foregroundColor(active ? uiInkPrimary : uiInkSecondary)
                    .frame(width: 18)
                Text(title)
                    .font(.system(size: 13, weight: active ? .semibold : .regular))
                    .foregroundColor(active ? uiInkPrimary : uiInkSecondary)
                Spacer()
            }
            .padding(.leading, 6)
            .padding(.trailing, 10)
            .frame(height: 36)
            .background(
                RoundedRectangle(cornerRadius: 9)
                    .fill(active ? Color.white : Color.clear)
                    .shadow(color: active ? Color.black.opacity(0.06) : .clear, radius: 4, y: 1.5)
            )
            .overlay(RoundedRectangle(cornerRadius: 9).stroke(active ? uiBorderHairline : Color.clear, lineWidth: 1))
        }
        .buttonStyle(PlainButtonStyle())
        .padding(.horizontal, 14)
    }

    // MARK: - Tab 0: Appearance
    private var appearanceTab: some View {
        VStack(alignment: .leading, spacing: 14) {
            modernCard(T("内置双猫", "Built-in 3D Cats"), hint: T("3D 实时雕塑 · 点击即刻切换", "Live 3D sculpt · Click to switch")) {
                HStack(spacing: 12) {
                    catShowcaseCard(
                        skin: .siamese,
                        title: T("暹罗猫", "Siamese"),
                        sub: T("娇小瘦脸 · 冰蓝眼", "Petite · Ice-Blue Eyes"),
                        stageTop: Color(red: 0.980, green: 0.965, blue: 0.937),
                        stageBot: Color(red: 0.945, green: 0.918, blue: 0.871),
                        selected: !model.isUsingCustomSkin && model.skin == .siamese
                    ) { actions.selectBuiltInSkin(.siamese) }

                    catShowcaseCard(
                        skin: .darkTabby,
                        title: T("黑烟虎斑狸花", "Dark Tabby"),
                        sub: T("圆润胖脸 · 柠檬绿眼", "Chubby · Green Eyes"),
                        stageTop: Color(red: 0.953, green: 0.961, blue: 0.976),
                        stageBot: Color(red: 0.906, green: 0.925, blue: 0.953),
                        selected: !model.isUsingCustomSkin && model.skin == .darkTabby
                    ) { actions.selectBuiltInSkin(.darkTabby) }
                }
            }

            modernCard(T("3D 配饰换装", "3D Accessories"), hint: model.isUsingCustomSkin ? T("3D 立体配饰仅对内置 3D 猫生效", "3D accessories apply to built-in 3D cats only") : T("与搭子猫共享解锁 · 小鱼干无感攒", "Shared unlock pool · Earn fish naturally")) {
                VStack(alignment: .leading, spacing: 8) {
                    if model.isUsingCustomSkin {
                        Text(T("当前启用的是自定义 2D 动图皮肤，3D 立体配饰仅对内置 3D 猫生效。", "Custom 2D skin is active — 3D accessories only apply to built-in 3D cats."))
                            .font(.system(size: 11))
                            .foregroundColor(uiAccentAmber)
                            .padding(.horizontal, 10)
                            .padding(.vertical, 6)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .background(RoundedRectangle(cornerRadius: 8).fill(uiAccentAmberSoft))
                    }
                    accessoryGrid(selected: model.accessory, isPartner: false)
                }
            }

            modernCard(T("小猫大小", "Cat Scale"), trailingBadge: "\(Int(round(model.scale * 100)))%") {
                VStack(spacing: 10) {
                    Slider(value: Binding(
                        get: { model.scale },
                        set: { v in
                            model.scale = v
                            actions.setScale(v, false)
                        }
                    ), in: 0.50...1.50, onEditingChanged: { editing in
                        if !editing { actions.setScale(model.scale, true) }
                    })
                    .accentColor(uiAccentInk)

                    let presets: [(Double, String)] = [
                        (0.62, T("迷你 62%", "62% Mini")),
                        (0.78, T("小号 78%", "78% Small")),
                        (1.0, T("中号 100%", "100% Standard")),
                        (1.25, T("大号 125%", "125% Large"))
                    ]
                    segmentedBar(
                        items: presets.map { $0.1 },
                        selectedIndex: presets.firstIndex { abs(model.scale - $0.0) < 0.02 } ?? -1
                    ) { idx in
                        model.scale = presets[idx].0
                        actions.setScale(presets[idx].0, true)
                    }
                }
            }

            modernCard(T("自定义 2D 动图皮肤", "Custom 2D Skins"), hint: T("支持 .zip / .gif / .png（不支持 3D 配饰）", "Import .zip / .gif / .png (no 3D accessories)")) {
                VStack(alignment: .leading, spacing: 10) {
                    if model.discoveredSkins.isEmpty {
                        Text(T("暂无已导入皮肤 — 复制下方 Prompt 发给 AI Agent 生成动图后直接导入即可使用", "No custom skins yet — copy the AI Agent prompt below and import your pack"))
                            .font(.system(size: 11.5))
                            .foregroundColor(uiInkMuted)
                    } else {
                        VStack(alignment: .leading, spacing: 6) {
                            ForEach(0..<model.discoveredSkins.count, id: \.self) { i in
                                let entry = model.discoveredSkins[i]
                                let active = model.isUsingCustomSkin && model.activeCustomSkinName?.caseInsensitiveCompare(entry.name) == .orderedSame
                                actionButton(entry.name, primary: active) {
                                    actions.selectCustomSkin(entry)
                                }
                            }
                        }
                    }
                    HStack(spacing: 10) {
                        actionButton(T("导入皮肤...", "Import..."), primary: true) { actions.importSkin() }
                        actionButton(T("复制 Prompt", "Copy Prompt")) { actions.copyAiPrompt() }
                        actionButton(T("皮肤目录", "Skins Folder")) { actions.openSkinsFolder() }
                        actionButton(T("制作教程", "Guide")) { actions.showAiGuide() }
                    }
                }
            }
        }
    }

    // MARK: - Tab 1: Behavior
    private var behaviorTab: some View {
        VStack(alignment: .leading, spacing: 14) {
            modernCard(T("猫咪性格预设", "Cat Personality"), hint: T("决定跟随积极性与互动脾气", "Controls follow mood & reactions")) {
                let rows: [(CatPersonality, String, String, String)] = [
                    (.aloof, T("高冷主子", "Aloof Boss"), "", T("爱跟不跟，大部分时间懒得理你，摸它还可能被拍开", "Follows on a whim; may swat your cursor away if petted")),
                    (.curious, T("好奇宝宝", "Curious Kitty"), T("默认", "Default"), T("像真猫一样慢半拍，停稳或逗它才过来，平时安静陪伴", "True-cat pacing: observes first, strolls over when invited")),
                    (.clingy, T("热情粘人", "Clingy Cat"), "", T("主动黏着你的毛线球，停稳后常主动凑近求摸", "Eagerly follows and loves getting petted")),
                    (.lazy, T("佛系懒猫", "Lazy Loaf"), "", T("慢吞吞走两步就想趴着睡觉，体力小、跑几秒就喘气", "Strolls slowly, naps fast, and tires quickly")),
                    (.chaotic, T("跑酷戏精", "Zoomies"), "", T("精力过剩，偶尔原地疯跑翻滚、突然起跳戏特别多", "Hyperactive zoomies with spontaneous rolls and pounces"))
                ]
                VStack(spacing: 6) {
                    ForEach(0..<rows.count, id: \.self) { i in
                        let r = rows[i]
                        let sel = model.personality == r.0
                        Button(action: { actions.setPersonality(r.0) }) {
                            HStack(spacing: 10) {
                                ZStack {
                                    Circle()
                                        .strokeBorder(sel ? uiAccentInk : uiBorderHairline, lineWidth: sel ? 5 : 1.5)
                                        .frame(width: 15, height: 15)
                                }
                                HStack(spacing: 6) {
                                    Text(r.1)
                                        .font(.system(size: 12.5, weight: .bold))
                                        .foregroundColor(uiInkPrimary)
                                    if !r.2.isEmpty {
                                        Text(r.2)
                                            .font(.system(size: 9.5, weight: .bold))
                                            .foregroundColor(uiAccentAmber)
                                            .padding(.horizontal, 6)
                                            .padding(.vertical, 1.5)
                                            .background(Capsule().fill(uiAccentAmberSoft))
                                    }
                                }
                                .frame(width: 118, alignment: .leading)
                                Text(r.3)
                                    .font(.system(size: 11.5))
                                    .foregroundColor(uiInkMuted)
                                    .lineLimit(1)
                                Spacer()
                            }
                            .padding(.horizontal, 12)
                            .frame(height: 38)
                            .background(RoundedRectangle(cornerRadius: 9).fill(sel ? uiSurfaceSubtle : Color.clear))
                            .overlay(RoundedRectangle(cornerRadius: 9).stroke(sel ? uiAccentInk : Color.clear, lineWidth: 1.3))
                        }
                        .buttonStyle(PlainButtonStyle())
                    }
                }
            }

            modernCard(T("跟随手感", "Follow Physics"), hint: T("只影响移动速度与跟手距离，不改变性格与互动", "Adjusts speed & follow distance only, not personality")) {
                let modes: [(FollowMode, String)] = [
                    (.yarnChase, T("逗毛线球", "Yarn Play")),
                    (.snappy, T("敏捷扑抓", "Snappy")),
                    (.chase, T("慵懒漫步", "Lazy Stroll")),
                    (.instantLock, T("零延迟紧跟", "Instant"))
                ]
                segmentedBar(
                    items: modes.map { $0.1 },
                    selectedIndex: modes.firstIndex { $0.0 == model.followMode } ?? 0
                ) { idx in
                    actions.setFollowMode(modes[idx].0)
                }
            }

            modernCard(T("休息、驱赶与待机", "Rest, Shoo & Standby")) {
                VStack(spacing: 0) {
                    toggleRow(T("闲置趴到边沿休息", "Perch on Edge When Idle"), T("大部分时间安静趴着，靠近逛游或逗它才过来", "Rests calmly on edge; follows only when you linger nearby"), Binding(get: { model.perchEnabled }, set: { actions.setPerchEnabled($0) }))
                    Divider().background(uiRowDivider).padding(.vertical, 8)
                    toggleRow(T("点击驱赶去右下角睡觉", "Click Cat to Shoo to Corner"), T("挡字时点它走开；拖到底边进入专注待机自己玩", "Click sends it away; drag to bottom edge for solo standby"), Binding(get: { model.shooEnabled }, set: { actions.setShooEnabled($0) }))
                    Divider().background(uiRowDivider).padding(.vertical, 8)
                    toggleRow(T("跑步疲劳喘气机制", "Running Stamina & Rest"), T("连续狂奔会原地趴平喘气，摸两下可回血", "Pants and rests after sprinting; pet to recover"), Binding(get: { model.fatigueEnabled }, set: { actions.setFatigueEnabled($0) }))

                    let standbyTxt = model.isInSelfPlay
                        ? T("解除专注待机 · 叫小猫回来", "Wake Cat from Solo Standby")
                        : (model.isInCornerShoo ? T("把小猫从角落叫回来", "Call Cat Back from Corner") : T("现在让小猫去右下角打盹", "Send Cat to Corner Nap Now"))
                    actionButton(standbyTxt, accentSoft: model.isInSelfPlay || model.isInCornerShoo) {
                        actions.toggleStandbyOrShoo()
                    }
                    .padding(.top, 12)
                }
            }
        }
    }

    // MARK: - Tab 2: System
    private var systemTab: some View {
        VStack(alignment: .leading, spacing: 14) {
            modernCard(T("互动体验", "Interactions")) {
                VStack(spacing: 0) {
                    toggleRow(T("打字联动拍爪 (Bongo Paws)", "Keyboard Bongo Paws"), T("仅感知按键活动、零字符记录", "Activity only, zero keylogging"), Binding(get: { model.keyboardEnabled }, set: { actions.setKeyboardEnabled($0) }))

                    VStack(spacing: 8) {
                        HStack(spacing: 10) {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(model.hasAccessibility ? T("辅助功能：已开启 ✓", "Accessibility: Granted ✓") : T("辅助功能：未开启", "Accessibility: Required"))
                                    .font(.system(size: 11.5, weight: .semibold))
                                    .foregroundColor(model.hasAccessibility ? Color(red: 0.086, green: 0.639, blue: 0.290) : uiAccentAmber)
                                Text(T("用于全局点击互动与文字光标避让", "Used for global click interactions & caret avoidance"))
                                    .font(.system(size: 10.5))
                                    .foregroundColor(uiInkMuted)
                            }
                            Spacer()
                            actionButton(model.hasAccessibility ? T("已开启 ✓", "Granted ✓") : T("去开启", "Open..."), primary: !model.hasAccessibility) {
                                actions.openAccessibility()
                            }
                            .frame(width: 96)
                        }
                        .padding(.horizontal, 10)
                        .padding(.vertical, 7)
                        .background(RoundedRectangle(cornerRadius: 8).fill(model.hasAccessibility ? uiSurfaceSubtle : uiAccentAmberSoft))

                        HStack(spacing: 10) {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(model.hasInputMonitoring ? T("输入监控：已开启 ✓", "Input Monitoring: Granted ✓") : T("输入监控：未开启", "Input Monitoring: Required"))
                                    .font(.system(size: 11.5, weight: .semibold))
                                    .foregroundColor(model.hasInputMonitoring ? Color(red: 0.086, green: 0.639, blue: 0.290) : uiAccentAmber)
                                Text(T("用于全局键盘打字拍爪（仅感知活动、零字符记录）", "Used for Bongo Paws typing (activity only, zero keylogging)"))
                                    .font(.system(size: 10.5))
                                    .foregroundColor(uiInkMuted)
                            }
                            Spacer()
                            actionButton(model.hasInputMonitoring ? T("已开启 ✓", "Granted ✓") : T("去开启", "Open..."), primary: !model.hasInputMonitoring) {
                                actions.openInputMonitoringSettings()
                            }
                            .frame(width: 96)
                        }
                        .padding(.horizontal, 10)
                        .padding(.vertical, 7)
                        .background(RoundedRectangle(cornerRadius: 8).fill(model.hasInputMonitoring ? uiSurfaceSubtle : uiAccentAmberSoft))

                        HStack(spacing: 6) {
                            Text(T("明明开了开关却检测不到？", "Enabled switches still not detected?"))
                                .font(.system(size: 10.5))
                                .foregroundColor(uiInkMuted)
                            Spacer()
                            Button(action: { actions.resetPermissions() }) {
                                Text(T("一键重置权限", "Reset Permissions"))
                                    .font(.system(size: 10.5, weight: .medium))
                                    .foregroundColor(uiInkSecondary)
                                    .padding(.horizontal, 9)
                                    .padding(.vertical, 3.5)
                                    .background(RoundedRectangle(cornerRadius: 6).fill(uiSurfaceSubtle))
                                    .overlay(RoundedRectangle(cornerRadius: 6).stroke(uiBorderHairline, lineWidth: 1))
                            }
                            .buttonStyle(PlainButtonStyle())
                        }
                        .padding(.horizontal, 2)
                        .padding(.top, 1)
                    }
                    .padding(.top, 8)

                    Divider().background(uiRowDivider).padding(.vertical, 8)
                    toggleRow(T("🎵 听歌律动陪伴", "🎵 Music Vibe Companion"), T("零权限感知系统播放状态，持续播放 2.5 秒后随节拍轻晃并飘小音符", "Zero-permission playback status detection; bobs gently with floating notes after 2.5s"), Binding(get: { model.musicVibeEnabled }, set: { actions.setMusicVibeEnabled($0) }))
                    Divider().background(uiRowDivider).padding(.vertical, 8)
                    toggleRow(T("喵叫与呼噜音效", "Meow & Purr Sound"), T("调节音量时喵叫，撸猫时温柔呼噜", "Meows on volume change and purrs when petted"), Binding(get: { model.soundEnabled }, set: { actions.setSoundEnabled($0) }))
                    Divider().background(uiRowDivider).padding(.vertical, 8)
                    toggleRow(T("完全鼠标穿透（绝不挡鼠标）", "Full Click-Through"), T("开启后全程不拦截点击与拖拽，保留跟随、摸头、打字、滚轮与喵叫", "Never blocks clicks or drags; keeps follow, petting, typing, scroll & meow"), Binding(get: { model.fullClickThrough }, set: { actions.setFullClickThrough($0) }))
                    Divider().background(uiRowDivider).padding(.vertical, 8)
                    HStack(spacing: 12) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(T("🌙 深夜暖光氛围", "🌙 Cozy Night-Lamp Glow"))
                                .font(.system(size: 12.5, weight: .bold))
                                .foregroundColor(uiInkPrimary)
                            Text(T("21:30–05:30 自动点亮暖台灯补光与猫窝角落小夜灯", "Soft rim glow & mini bed lamp during 21:30–05:30"))
                                .font(.system(size: 11))
                                .foregroundColor(uiInkMuted)
                        }
                        Spacer()
                        let nightOpts: [(String, String)] = [
                            ("auto", T("自动深夜", "Auto")),
                            ("on", T("始终暖光", "Always On")),
                            ("off", T("关闭", "Off"))
                        ]
                        segmentedBar(
                            items: nightOpts.map { $0.1 },
                            selectedIndex: nightOpts.firstIndex { $0.0 == model.nightGlowMode } ?? 0
                        ) { idx in
                            actions.setNightGlowMode(nightOpts[idx].0)
                        }
                        .frame(width: 216)
                    }
                    Divider().background(uiRowDivider).padding(.vertical, 8)
                    HStack(spacing: 12) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(T("☔ 桌面微气候", "☔ Desktop Micro-Weather"))
                                .font(.system(size: 12.5, weight: .bold))
                                .foregroundColor(uiInkPrimary)
                            Text(T("极简小雨打伞、轻雪留爪印、角落萤火虫（自动仅深夜偶发 2 只）", "Rain umbrella, snow paw prints, or fireflies (auto = 2 fireflies at night)"))
                                .font(.system(size: 11))
                                .foregroundColor(uiInkMuted)
                        }
                        Spacer()
                        let weatherOpts: [(String, String)] = [
                            ("off", T("关闭", "Off")),
                            ("rain", T("小雨", "Rain")),
                            ("snow", T("轻雪", "Snow")),
                            ("firefly", T("萤火虫", "Firefly")),
                            ("auto", T("自动", "Auto"))
                        ]
                        segmentedBar(
                            items: weatherOpts.map { $0.1 },
                            selectedIndex: weatherOpts.firstIndex { $0.0 == model.weatherMode } ?? 0
                        ) { idx in
                            actions.setWeatherMode(weatherOpts[idx].0)
                        }
                        .frame(width: 266)
                    }
                    Divider().background(uiRowDivider).padding(.vertical, 8)
                    toggleRow(T("自动偶发大型彩蛋（贴贴屏幕 / 爬墙翻正 / 抢大鱼干）", "Auto Big Easter Eggs (Screen Press / Spider / Fish Tug)"), T("默认关闭避免办公突袭；关闭时仍可通过菜单或设置随时手动触发", "Off by default to avoid surprises; manual triggers stay available"), Binding(get: { model.autoBigEggsEnabled }, set: { actions.setAutoBigEggsEnabled($0) }))
                    Divider().background(uiRowDivider).padding(.vertical, 8)
                    toggleRow(T("全屏游戏 / 视频自动隐身", "Auto-Hide in Fullscreen"), T("全屏播放视频或游戏时自动藏起", "Automatically hides during fullscreen videos/games"), Binding(get: { model.autoHideFullscreen }, set: { actions.setAutoHideFullscreen($0) }))
                }
            }

            modernCard(T("🏡 猫窝与皮肤", "🏡 Cat Bed & Skins"), hint: T("拎猫靠近磁吸安静收纳 · 露头直接拎出", "Drop cat in for quiet nap · Drag head to pick up")) {
                VStack(alignment: .leading, spacing: 11) {
                    toggleRow(
                        T("启用角落猫窝", "Enable Corner Cat Bed"),
                        T("支持拖动换位、双击叫猫出窝、右键打开桌面玩具盒菜单", "Drag to move, double-click to wake, right-click for toy-box menu"),
                        Binding(get: { model.catBedEnabled }, set: { actions.setCatBedEnabled($0) })
                    )

                    Divider().background(uiRowDivider)

                    HStack(spacing: 12) {
                        Text(T("猫窝房型", "Bed Layout"))
                            .font(.system(size: 11.5, weight: .semibold))
                            .foregroundColor(uiInkSecondary)
                        Spacer()
                        let layoutOpts: [(CatBedLayout, String)] = [
                            (.auto, T("自动", "Auto")),
                            (.single, T("单人间", "Single")),
                            (.double, T("双人间", "Double"))
                        ]
                        segmentedBar(
                            items: layoutOpts.map { $0.1 },
                            selectedIndex: layoutOpts.firstIndex { $0.0 == model.catBedLayout } ?? 0
                        ) { idx in
                            actions.setCatBedLayout(layoutOpts[idx].0)
                        }
                        .frame(width: 216)
                    }

                    catBedSkinGrid
                }
            }

            modernCard(T("双猫同屏陪伴", "Dual-Cat Companion")) {
                VStack(alignment: .leading, spacing: 11) {
                    toggleRow(
                        T("开启双猫同屏陪伴", "Enable Dual-Cat Companion"),
                        T("两只独立活猫，支持各自拎起放窗、独立性格与配饰", "Two independent cats with separate dragging, personality & accessories"),
                        Binding(get: { model.dualCatEnabled }, set: { actions.setDualCatEnabled($0) })
                    )
                    if model.dualCatEnabled {
                        Divider().background(uiRowDivider)
                        VStack(alignment: .leading, spacing: 6) {
                            Text(T("搭子毛色", "Partner Fur"))
                                .font(.system(size: 11.5, weight: .semibold))
                                .foregroundColor(uiInkSecondary)
                            let skinOpts: [(String?, String)] = [
                                (nil, T("自动配对", "Auto-Pair")),
                                (CatSkin.siamese.rawValue, T("暹罗", "Siamese")),
                                (CatSkin.darkTabby.rawValue, T("黑烟狸花", "Dark Tabby"))
                            ]
                            segmentedBar(
                                items: skinOpts.map { $0.1 },
                                selectedIndex: skinOpts.firstIndex { $0.0 == model.partnerSkinOverride } ?? 0
                            ) { idx in
                                actions.setPartnerSkin(skinOpts[idx].0)
                            }
                        }

                        VStack(alignment: .leading, spacing: 6) {
                            Text(T("搭子性格", "Partner Personality"))
                                .font(.system(size: 11.5, weight: .semibold))
                                .foregroundColor(uiInkSecondary)
                            let persOpts: [(String?, String)] = [
                                (nil, T("自动反差", "Auto")),
                                (CatPersonality.aloof.rawValue, T("高冷", "Aloof")),
                                (CatPersonality.curious.rawValue, T("好奇", "Curious")),
                                (CatPersonality.clingy.rawValue, T("粘人", "Clingy")),
                                (CatPersonality.lazy.rawValue, T("懒猫", "Lazy")),
                                (CatPersonality.chaotic.rawValue, T("跑酷", "Chaotic"))
                            ]
                            segmentedBar(
                                items: persOpts.map { $0.1 },
                                selectedIndex: persOpts.firstIndex { $0.0 == model.partnerPersonalityOverride } ?? 0
                            ) { idx in
                                actions.setPartnerPersonality(persOpts[idx].0)
                            }
                        }

                        VStack(alignment: .leading, spacing: 6) {
                            Text(T("搭子配饰（共享解锁池）", "Partner Accessory (Shared Unlocks)"))
                                .font(.system(size: 11.5, weight: .semibold))
                                .foregroundColor(uiInkSecondary)
                            accessoryGrid(selected: model.partnerAccessory, isPartner: true)
                        }
                    }
                }
            }

            modernCard(T("语言与显示状态", "Language & Visibility")) {
                VStack(spacing: 0) {
                    toggleRow(T("暂时隐藏小猫", "Pause / Hide Cat"), T("临时隐藏桌面小猫，菜单栏随时唤出", "Temporarily hide cat while keeping menu bar active"), Binding(get: { model.paused }, set: { actions.setPaused($0) }))
                    Divider().background(uiRowDivider).padding(.vertical, 9)

                    HStack {
                        Text(T("界面语言 / Language", "Language / 界面语言"))
                            .font(.system(size: 12.5, weight: .bold))
                            .foregroundColor(uiInkPrimary)
                        Spacer()
                        segmentedBar(items: ["简体中文", "English"], selectedIndex: model.isChinese ? 0 : 1) { idx in
                            actions.setLanguage(idx == 0)
                        }
                        .frame(width: 196)
                    }
                }
            }
        }
    }

    // MARK: - Tab 3: Play & About
    private var playAboutTab: some View {
        let eggs: [(id: String, icon: String, title: String, hint: String, comment: String)] = [
            ("WindowMagnet", "🧲", T("窗沿磁吸", "Window Magnet"), T("拎起小猫靠近窗口顶边轻轻放下", "Hold cat gently near a window top edge"), T("啪嗒稳稳落窗，像一块小猫磁铁", "Snapped onto the ledge like a magnet")),
            ("WindowPopUp", "🚀", T("颠猫弹簧", "Window Bounce"), T("把停着小猫的窗口快速往上推", "Shove a window upward with a cat on top"), T("连猫带窗一起起飞，落地还弹一下", "Launched sky-high with a springy landing")),
            ("LiquidPancake", "🥞", T("流体猫饼", "Liquid Pancake"), T("慢慢把窗口顶到屏幕最上沿挤压", "Press a perched cat toward the top edge"), T("猫是液体做的，压扁还能 duang 回弹", "Cats are liquid — squished & bounced back")),
            ("PaperGameOver", "📄", T("纸片复活", "Paper Revive"), T("窗口把猫彻底压扁时会发生什么？", "What happens if a window squishes it flat?"), T("拍成 2D 纸片也挡不住本喵原地复活", "Flattened to paper, yet respawned cleanly")),
            ("FlingBite", "😤", T("甩飞反咬", "Fling & Bite"), T("高速横向猛甩停着小猫的窗口", "Fling a window sideways with a cat perched"), T("敢甩本喵？记仇冲回来啃一口鼠标", "Dared to fling it? Ran back to chomp")),
            ("PortalHop", "🌀", T("空间猫洞", "Portal Hop"), T("静置小猫一会儿，看它去远方休息", "Let it wander far away to take a nap"), T("钻进金色猫洞瞬移，比走路快多了", "Dove right through a golden cat portal")),
            ("TreatLick", "🍖", T("喵条炫光", "Treat Feast"), T("用顶部按钮掏出猫条耐心喂到底", "Offer a treat stick till it's finished"), T("吧唧吧唧舔光光，开心到原地呼噜", "Licked spotless and purred in pure bliss")),
            ("LaserHunt", "🔴", T("迷失红点", "Laser Hunt"), T("打开激光笔陪它追一会儿再关灯", "Play with the laser dot, then turn it off"), T("灯一关原地歪头：小红点飞哪去啦？", "Lights off! Tilted head searching for it")),
            ("CatBoxPlay", "🏡", T("温暖猫窝", "Cozy Cat Bed"), T("拎起小猫放进角落猫窝，或点击猫窝与它互动", "Carry your cat into the corner bed, or click the bed to interact"), T("拎回猫窝安心打盹，才是桌面的正确打开方式", "Tucked into a cozy bed — the proper way to nap on desktop")),
            ("EdgePeekaboo", "👀", T("门框躲猫猫", "Edge Peekaboo"), T("静待一会儿，留意屏幕左右边缘的小动静", "Wait quietly and watch the left/right edges"), T("探头偷瞄被抓包啦，咻地缩回去再偷看一眼", "Caught peeking! Zipped back for one more glance")),
            ("YarnBallSoccer", "🧶", T("桌面足球队", "Yarn Soccer"), T("用顶部按钮扔出毛线球让小猫自己踢着玩", "Toss a yarn ball for autonomous batting"), T("一巴掌拍飞又追回来，双猫还能踢友谊赛", "Batted across windows and chased right back!")),
            ("MidnightCompanion", "🌙", T("深夜守夜人", "Night Watch"), T("在深夜 21:30–05:30 或开启始终暖光陪伴", "Keep company 21:30–05:30 or turn on Warm Lamp"), T("柔柔小夜灯亮起，有猫陪你熬夜超安心", "A soft desk-lamp glow makes late nights cozy")),
            ("ClipboardCourier", "🐟", T("代码搬运工", "Code Courier"), T("按下 Cmd+C 再 Cmd+V 让小猫叼着小鱼干替你搬运", "Press Cmd+C then Cmd+V to let your cat carry a mini fish"), T("复制时小猫嘴里横叼一条小鱼干替你搬运，粘贴时潇洒甩给你", "Carries a mini fish crosswise on copy and flicks it on paste")),
            ("GlassBoop", "🐾", T("打破次元壁", "Fourth Wall Boop"), T("等待小猫贴近屏幕玻璃，或从菜单点贴贴屏幕", "Wait for a close-up, or trigger Press on Screen"), T("哈一口白雾，再按上一枚粉嫩梅花印", "Fogged the glass and left a pink plum paw print")),
            ("FishTugOfWar", "🐟", T("鱼干拔河赛", "Fish Tug-of-War"), T("从状态栏或猫窝右键扔出一条金色大鱼干", "Toss a golden dried fish from the menu"), T("只要鱼干够大，两只猫能原地拔河扯两半", "One giant golden fish, two tug-of-war champions!")),
            ("SpiderRighting", "🕷️", T("牛顿已下线", "Gravity Offline"), T("从状态栏或猫窝右键触发蜘蛛猫爬墙翻正", "Trigger Spider Cat climb from the menu"), T("爬墙倒挂天花板，松爪空中 180° 优雅翻正", "Wall climb, ceiling walk & mid-air 180° righting!"))
        ]
        let foundCount = eggs.filter { model.discoveredEggs.contains($0.id) }.count

        return VStack(alignment: .leading, spacing: 14) {
            modernCard(
                T("📖 桌面彩蛋图鉴", "📖 Discovery Log"),
                hint: T("静默收集 · 每解锁 +3🐟", "Silent unlocks · +3🐟 each"),
                trailingBadge: T("已发现 \(foundCount) / 16", "\(foundCount) / 16")
            ) {
                VStack(spacing: 8) {
                    ForEach(0..<8, id: \.self) { row in
                        HStack(spacing: 10) {
                            ForEach(0..<2, id: \.self) { col in
                                let egg = eggs[row * 2 + col]
                                let unlocked = model.discoveredEggs.contains(egg.id)
                                HStack(alignment: .center, spacing: 10) {
                                    ZStack {
                                        RoundedRectangle(cornerRadius: 9)
                                            .fill(unlocked ? Color(red: 1.0, green: 0.945, blue: 0.800) : Color.white.opacity(0.75))
                                            .frame(width: 34, height: 34)
                                            .overlay(RoundedRectangle(cornerRadius: 9).stroke(unlocked ? uiAccentAmber.opacity(0.32) : uiBorderHairline, lineWidth: 0.9))
                                        Text(unlocked ? egg.icon : "？")
                                            .font(.system(size: unlocked ? 16 : 15, weight: .bold))
                                            .foregroundColor(unlocked ? uiInkPrimary : uiInkMuted)
                                    }
                                    VStack(alignment: .leading, spacing: 2.5) {
                                        HStack(spacing: 4) {
                                            Text(unlocked ? egg.title : T("未发现彩蛋", "Undiscovered"))
                                                .font(.system(size: 11.5, weight: .bold))
                                                .foregroundColor(unlocked ? uiInkPrimary : uiInkSecondary)
                                                .lineLimit(1)
                                            Spacer(minLength: 2)
                                            if unlocked {
                                                Text("✓")
                                                    .font(.system(size: 10, weight: .bold))
                                                    .foregroundColor(Color(red: 0.086, green: 0.639, blue: 0.290))
                                                    .padding(.horizontal, 5)
                                                    .padding(.vertical, 1)
                                                    .background(Capsule().fill(Color(red: 0.886, green: 0.969, blue: 0.914)))
                                            } else {
                                                Text("+3🐟")
                                                    .font(.system(size: 9.5, weight: .semibold))
                                                    .foregroundColor(uiInkMuted)
                                                    .padding(.horizontal, 5)
                                                    .padding(.vertical, 1)
                                                    .background(Capsule().fill(Color.white.opacity(0.85)))
                                                    .overlay(Capsule().stroke(uiBorderHairline, lineWidth: 0.7))
                                            }
                                        }
                                        Text(unlocked ? egg.comment : egg.hint)
                                            .font(.system(size: 10))
                                            .foregroundColor(unlocked ? uiInkSecondary : uiInkMuted)
                                            .lineLimit(2)
                                    }
                                }
                                .padding(.horizontal, 10)
                                .padding(.vertical, 8)
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .frame(minHeight: 58)
                                .background(
                                    RoundedRectangle(cornerRadius: 10.5)
                                        .fill(unlocked ? Color(red: 1.0, green: 0.976, blue: 0.922) : uiSurfaceSubtle)
                                )
                                .overlay(
                                    RoundedRectangle(cornerRadius: 10.5)
                                        .stroke(unlocked ? uiAccentAmber.opacity(0.42) : uiBorderHairline.opacity(0.9), lineWidth: unlocked ? 1.15 : 1)
                                )
                            }
                        }
                    }
                }
            }

            modernCard(T("玩法试玩与真实触发手势", "Actions & Real Triggers"), hint: T("点击即刻演示（隐藏时自动唤出）", "Click to demo (auto-shows if hidden)")) {
                let actionsList: [(Int, String, String)] = [
                    (0, T("扭屁股扑跳", "Pounce"), T("中距来回晃鼠标", "Wiggle cursor mid-range")),
                    (1, T("莫名抓蝴蝶", "Butterfly"), T("原地发呆偶发", "Idle spontaneous")),
                    (2, T("360° 呼噜", "Purr Spin"), T("贴身轻抚猫头", "Rub cursor on head")),
                    (3, T("猛晃晕倒", "Dizzy"), T("附近快速画圈", "Spin or shake fast")),
                    (4, T("滚轮翻滚", "Roll"), T("停稳滚轮滚动", "Scroll wheel near cat")),
                    (5, T("大声喵叫!", "Meow!"), T("调系统音量", "Adjust system volume")),
                    (6, T("伸大懒腰", "Stretch"), T("休息前摇 / 闲置", "Pre-nap stretch")),
                    (7, T("累趴喘气", "Tired"), T("连续疾跑疲劳", "Sprint until tired")),
                    (8, T("拎起晃荡", "Scruff"), T("按住身体拖到屏幕底边", "Drag body to bottom edge")),
                    (9, T("边沿偷看", "Edge Peek"), T("闲置自动去底边", "Idle dock perch")),
                    (10, T("趴下睡觉", "Sleep"), T("轻点去角落睡", "Click cat to nap")),
                    (11, T("起床伸展", "Wake Up"), T("靠近 / 轻抚唤醒", "Approach or pet"))
                ]
                VStack(spacing: 8) {
                    ForEach(0..<4, id: \.self) { row in
                        HStack(spacing: 10) {
                            ForEach(0..<3, id: \.self) { col in
                                let item = actionsList[row * 3 + col]
                                Button(action: { actions.triggerDemoAction(item.0) }) {
                                    VStack(spacing: 2) {
                                        Text(item.1)
                                            .font(.system(size: 12, weight: .semibold))
                                            .foregroundColor(uiInkPrimary)
                                            .lineLimit(1)
                                        Text(item.2)
                                            .font(.system(size: 10))
                                            .foregroundColor(uiInkMuted)
                                            .lineLimit(1)
                                    }
                                    .frame(maxWidth: .infinity)
                                    .frame(height: 44)
                                    .background(RoundedRectangle(cornerRadius: 8.5).fill(uiSurfaceSubtle))
                                    .overlay(RoundedRectangle(cornerRadius: 8.5).stroke(uiBorderHairline, lineWidth: 1))
                                }
                                .buttonStyle(PlainButtonStyle())
                            }
                        }
                    }
                }
            }

            modernCard(T("关于与版本更新", "About & Updates")) {
                HStack(spacing: 16) {
                    ZStack {
                        RoundedRectangle(cornerRadius: 15)
                            .fill(
                                LinearGradient(
                                    gradient: Gradient(colors: [Color.white, Color(red: 0.972, green: 0.980, blue: 0.992)]),
                                    startPoint: .top,
                                    endPoint: .bottom
                                )
                            )
                            .shadow(color: Color.black.opacity(0.06), radius: 4, y: 1.5)
                        Image(nsImage: activeAvatarImage)
                            .resizable()
                            .interpolation(.high)
                            .aspectRatio(contentMode: .fit)
                            .padding(6)
                    }
                    .frame(width: 68, height: 68)
                    .overlay(RoundedRectangle(cornerRadius: 15).stroke(uiBorderHairline, lineWidth: 1))
                    VStack(alignment: .leading, spacing: 4) {
                        Text("CatCursor v\(AppVersion.current) · macOS Universal")
                            .font(.system(size: 14, weight: .bold))
                            .foregroundColor(uiInkPrimary)
                        Text(T("开源地址 github.com/Duye0120/cat-cursor · 快捷键 ⌥⇧C 随时呼出", "github.com/Duye0120/cat-cursor · Press ⌥⇧C anytime"))
                            .font(.system(size: 11))
                            .foregroundColor(uiInkMuted)
                        HStack(spacing: 10) {
                            let updLbl = model.updateTag != nil
                                ? T("升级到 \(model.updateTag!)", "Update to \(model.updateTag!)")
                                : T("检查更新", "Check Updates")
                            actionButton(updLbl, primary: model.updateTag != nil) { actions.checkUpdates() }
                                .frame(width: 144)
                            actionButton("GitHub") {
                                if let url = URL(string: "https://github.com/Duye0120/cat-cursor/releases") {
                                    NSWorkspace.shared.open(url)
                                }
                            }
                            .frame(width: 88)
                        }
                        .padding(.top, 6)
                    }
                    Spacer()
                }
            }

            modernCard(T("极客调试", "Developer Debug"), hint: T("仅用于观察 3D 骨架", "For inspecting the 3D rig")) {
                toggleRow(T("显示 3D 骨骼线框", "Show 3D Skeleton"), T("实时显示 3D 骨架关节点连线", "Visualize articulated 3D rig joints"), Binding(get: { model.showBones }, set: { actions.setShowBones($0) }))
            }
        }
    }

    // MARK: - Reusable Modern Components
    private func modernCard<Content: View>(_ title: String, hint: String? = nil, trailingBadge: String? = nil, @ViewBuilder content: () -> Content) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Text(title)
                    .font(.system(size: 12.5, weight: .bold))
                    .foregroundColor(uiInkPrimary)
                Spacer()
                if let hint = hint {
                    Text(hint)
                        .font(.system(size: 11))
                        .foregroundColor(uiInkMuted)
                }
                if let badge = trailingBadge {
                    Text(badge)
                        .font(.system(size: 11.5, weight: .bold))
                        .foregroundColor(uiInkPrimary)
                        .padding(.horizontal, 9)
                        .padding(.vertical, 3)
                        .background(Capsule().fill(uiSurfaceSubtle))
                }
            }
            content()
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(
            RoundedRectangle(cornerRadius: 14)
                .fill(Color.white)
                .shadow(color: Color.black.opacity(0.035), radius: 6, y: 2)
        )
        .overlay(RoundedRectangle(cornerRadius: 14).stroke(uiBorderHairline, lineWidth: 1))
    }

    private func catShowcaseCard(skin: CatSkin, title: String, sub: String, stageTop: Color, stageBot: Color, selected: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            VStack(alignment: .leading, spacing: 0) {
                ZStack(alignment: .topTrailing) {
                    LinearGradient(gradient: Gradient(colors: [stageTop, stageBot]), startPoint: .top, endPoint: .bottom)
                        .frame(height: 112)
                        .overlay(
                            Image(nsImage: CatPreviewCache.preview(skin: skin, accessory: model.accessory))
                                .resizable()
                                .interpolation(.high)
                                .aspectRatio(contentMode: .fit)
                                .padding(.vertical, 8)
                                .padding(.horizontal, 12)
                        )
                        .clipShape(RoundedRectangle(cornerRadius: 9))

                    if selected {
                        ZStack {
                            Circle().fill(uiAccentInk).frame(width: 20, height: 20)
                            Image(systemName: "checkmark")
                                .font(.system(size: 10, weight: .bold))
                                .foregroundColor(.white)
                        }
                        .padding(8)
                    } else {
                        Circle()
                            .strokeBorder(uiBorderHairline, lineWidth: 1.3)
                            .background(Circle().fill(Color.white.opacity(0.65)))
                            .frame(width: 20, height: 20)
                            .padding(8)
                    }
                }
                .padding(6)

                HStack(alignment: .center) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(title)
                            .font(.system(size: 13.5, weight: .bold))
                            .foregroundColor(uiInkPrimary)
                        Text(sub)
                            .font(.system(size: 11))
                            .foregroundColor(uiInkMuted)
                    }
                    Spacer()
                    if selected {
                        Text(T("陪伴中", "Active"))
                            .font(.system(size: 10, weight: .bold))
                            .foregroundColor(uiAccentAmber)
                            .padding(.horizontal, 7)
                            .padding(.vertical, 2.5)
                            .background(Capsule().fill(uiAccentAmberSoft))
                    }
                }
                .padding(.horizontal, 12)
                .padding(.top, 4)
                .padding(.bottom, 10)
            }
            .frame(maxWidth: .infinity)
            .background(RoundedRectangle(cornerRadius: 12).fill(Color.white))
            .overlay(RoundedRectangle(cornerRadius: 12).stroke(selected ? uiAccentInk : uiBorderHairline, lineWidth: selected ? 1.8 : 1))
        }
        .buttonStyle(PlainButtonStyle())
    }

    private var catBedSkinGrid: some View {
        let skins = CatBedSkin.allCases
        return VStack(spacing: 8) {
            ForEach(0..<2, id: \.self) { row in
                HStack(spacing: 9) {
                    ForEach(0..<2, id: \.self) { col in
                        let idx = row * 2 + col
                        if idx < skins.count {
                            let bed = skins[idx]
                            let sel = (model.catBedSkin == bed)
                            let price = bed.fishPrice
                            let unlocked = bed.isFreeByDefault || model.unlockedBedSkins.contains(bed.rawValue)
                            let canAfford = model.fishTreats >= price
                            let badgeText: String = {
                                if sel { return T("使用中", "Active") }
                                if bed.isFreeByDefault { return T("免费", "Free") }
                                if unlocked { return T("已解锁", "Owned") }
                                return "🔒 \(price)🐟"
                            }()
                            let badgeBg: Color = sel
                                ? Color.white.opacity(0.20)
                                : (unlocked ? Color(red: 0.886, green: 0.969, blue: 0.914) : (canAfford ? uiAccentAmberSoft : Color.white.opacity(0.9)))
                            let badgeFg: Color = sel
                                ? .white
                                : (unlocked ? Color(red: 0.086, green: 0.639, blue: 0.290) : (canAfford ? uiAccentAmber : uiInkMuted))
                            let badgeStroke: Color = sel
                                ? Color.white.opacity(0.35)
                                : (unlocked ? Color(red: 0.086, green: 0.639, blue: 0.290).opacity(0.28) : (canAfford ? uiAccentAmber.opacity(0.35) : uiBorderHairline))
                            Button(action: { actions.selectOrUnlockBedSkin(bed) }) {
                                HStack(spacing: 9) {
                                    Group {
                                        if let preview = CatBedSdfBaker.bakePreview(skin: bed, width: 96, height: 80) {
                                            Image(nsImage: preview)
                                                .resizable()
                                                .interpolation(.high)
                                                .aspectRatio(contentMode: .fit)
                                                .padding(2)
                                        } else {
                                            Text(bed.iconEmoji)
                                                .font(.system(size: 18))
                                        }
                                    }
                                    .frame(width: 44, height: 38)
                                    .background(RoundedRectangle(cornerRadius: 8).fill(sel ? Color.white.opacity(0.18) : Color.white))
                                    .overlay(RoundedRectangle(cornerRadius: 8).stroke(sel ? Color.white.opacity(0.28) : uiBorderHairline, lineWidth: 0.9))
                                    VStack(alignment: .leading, spacing: 2) {
                                        Text(bed.localizedShortTitle(isChinese: model.isChinese))
                                            .font(.system(size: 12, weight: .bold))
                                            .foregroundColor(sel ? .white : uiInkPrimary)
                                            .lineLimit(1)
                                        Text(bed.localizedDisplayName(isChinese: model.isChinese))
                                            .font(.system(size: 9.5))
                                            .foregroundColor(sel ? Color.white.opacity(0.82) : uiInkMuted)
                                            .lineLimit(1)
                                    }
                                    Spacer(minLength: 4)
                                    Text(badgeText)
                                        .font(.system(size: 9.5, weight: .bold))
                                        .foregroundColor(badgeFg)
                                        .padding(.horizontal, 6)
                                        .padding(.vertical, 2)
                                        .background(Capsule().fill(badgeBg))
                                        .overlay(Capsule().stroke(badgeStroke, lineWidth: 0.8))
                                }
                                .padding(.horizontal, 10)
                                .padding(.vertical, 8)
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .frame(height: 58)
                                .background(RoundedRectangle(cornerRadius: 10.5).fill(sel ? uiAccentInk : uiSurfaceSubtle))
                                .overlay(RoundedRectangle(cornerRadius: 10.5).stroke(sel ? uiAccentInk : uiBorderHairline.opacity(0.9), lineWidth: sel ? 1.4 : 1))
                            }
                            .buttonStyle(PlainButtonStyle())
                        }
                    }
                }
            }
        }
    }

    private func accessoryGrid(selected: CatAccessory, isPartner: Bool) -> some View {
        let items: [(CatAccessory, String, String)] = [
            (.none, "nosign", T("裸猫", "None")),
            (.bellCollar, "bell.fill", T("红铃铛", "Bell")),
            (.scarf, "wind", T("薄荷围巾", "Scarf")),
            (.sunglasses, "eyeglasses", T("飞行墨镜", "Shades")),
            (.pinkBow, "gift.fill", T("樱花结", "Bow")),
            (.tangerine, "sun.max.fill", T("小橘子", "Citrus")),
            (.crown, "crown.fill", T("小皇冠", "Crown")),
            (.headphones, "headphones", T("小耳机", "Phones"))
        ]
        return VStack(spacing: 8) {
            ForEach(0..<2, id: \.self) { row in
                HStack(spacing: 9) {
                    ForEach(0..<4, id: \.self) { col in
                        let item = items[row * 4 + col]
                        let sel = (selected == item.0)
                        let price = item.0.fishPrice
                        let unlocked = (price == 0) || model.unlockedAccessories.contains(item.0.rawValue)
                        let canAfford = model.fishTreats >= price
                        Button(action: { actions.unlockOrSelectAccessory(item.0, isPartner) }) {
                            ZStack(alignment: .topTrailing) {
                                VStack(spacing: 5) {
                                    Image(systemName: item.1)
                                        .font(.system(size: 13.5, weight: .semibold))
                                        .foregroundColor(sel ? .white : (unlocked ? uiInkSecondary : uiInkMuted))
                                    Text(item.2)
                                        .font(.system(size: 11, weight: sel ? .semibold : .regular))
                                        .foregroundColor(sel ? .white : (unlocked ? uiInkPrimary : uiInkSecondary))
                                        .lineLimit(1)
                                }
                                .frame(maxWidth: .infinity)
                                .frame(height: 54)
                                .background(RoundedRectangle(cornerRadius: 10).fill(sel ? uiAccentInk : uiSurfaceSubtle))
                                .overlay(RoundedRectangle(cornerRadius: 10).stroke(sel ? uiAccentInk : uiBorderHairline.opacity(0.85), lineWidth: 1))

                                if !unlocked {
                                    Text("🔒\(price)🐟")
                                        .font(.system(size: 9, weight: .bold))
                                        .foregroundColor(canAfford ? uiAccentAmber : uiInkMuted)
                                        .padding(.horizontal, 5)
                                        .padding(.vertical, 1.5)
                                        .background(Capsule().fill(canAfford ? uiAccentAmberSoft : Color.white.opacity(0.9)))
                                        .overlay(Capsule().stroke(canAfford ? uiAccentAmber.opacity(0.35) : uiBorderHairline, lineWidth: 0.8))
                                        .padding(4)
                                }
                            }
                        }
                        .buttonStyle(PlainButtonStyle())
                    }
                }
            }
        }
    }

    private func segmentedBar(items: [String], selectedIndex: Int, onSelect: @escaping (Int) -> Void) -> some View {
        HStack(spacing: 3) {
            ForEach(0..<items.count, id: \.self) { i in
                let sel = (i == selectedIndex)
                Button(action: { onSelect(i) }) {
                    Text(items[i])
                        .font(.system(size: 11.5, weight: sel ? .semibold : .regular))
                        .foregroundColor(sel ? uiInkPrimary : uiInkSecondary)
                        .lineLimit(1)
                        .frame(maxWidth: .infinity)
                        .frame(height: 28)
                        .background(
                            RoundedRectangle(cornerRadius: 7)
                                .fill(sel ? Color.white : Color.clear)
                                .shadow(color: sel ? Color.black.opacity(0.07) : .clear, radius: 2.5, y: 1)
                        )
                }
                .buttonStyle(PlainButtonStyle())
            }
        }
        .padding(3)
        .background(RoundedRectangle(cornerRadius: 9).fill(uiSurfaceSubtle))
        .overlay(RoundedRectangle(cornerRadius: 9).stroke(uiBorderHairline.opacity(0.85), lineWidth: 1))
    }

    private func actionButton(_ title: String, primary: Bool = false, subtle: Bool = false, accentSoft: Bool = false, action: @escaping () -> Void) -> some View {
        let bg: Color = primary ? uiAccentInk : (accentSoft ? uiAccentAmberSoft : (subtle ? uiSurfaceSubtle : Color.white))
        let fg: Color = primary ? .white : (accentSoft ? uiAccentAmber : uiInkPrimary)
        let bd: Color = primary ? uiAccentInk : (accentSoft ? uiAccentAmber.opacity(0.45) : uiBorderHairline)
        return Button(action: action) {
            Text(title)
                .font(.system(size: 12, weight: (primary || accentSoft) ? .semibold : .regular))
                .foregroundColor(fg)
                .lineLimit(1)
                .frame(maxWidth: .infinity)
                .frame(height: 32)
                .background(RoundedRectangle(cornerRadius: 8.5).fill(bg))
                .overlay(RoundedRectangle(cornerRadius: 8.5).stroke(bd, lineWidth: 1))
        }
        .buttonStyle(PlainButtonStyle())
    }

    private func toggleRow(_ title: String, _ desc: String, _ binding: Binding<Bool>) -> some View {
        HStack {
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                    .font(.system(size: 12.5, weight: .bold))
                    .foregroundColor(uiInkPrimary)
                Text(desc)
                    .font(.system(size: 11))
                    .foregroundColor(uiInkMuted)
            }
            Spacer()
            Toggle("", isOn: binding)
                .labelsHidden()
                .toggleStyle(SwitchToggleStyle())
        }
    }
}

final class SettingsWindowController: NSWindowController {
    let model = SettingsStateModel()

    init(actions: SettingsActions) {
        let rootView = CatSettingsRootView(model: model, actions: actions)
        let hosting = NSHostingView(rootView: rootView)
        let win = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 840, height: 610),
            styleMask: [.titled, .closable, .miniaturizable],
            backing: .buffered,
            defer: false
        )
        win.contentView = hosting
        win.isReleasedWhenClosed = false
        win.center()
        win.title = "CatCursor"
        super.init(window: win)
    }

    required init?(coder: NSCoder) { fatalError() }

    func showAndFocus() {
        window?.title = model.isChinese ? "CatCursor 设置" : "CatCursor Preferences"
        window?.center()
        showWindow(nil)
        NSApplication.shared.activate(ignoringOtherApps: true)
        window?.makeKeyAndOrderFront(nil)
    }
}
