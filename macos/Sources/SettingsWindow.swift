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
    @Published var shooEnabled: Bool = true
    @Published var fatigueEnabled: Bool = true
    @Published var keyboardEnabled: Bool = true
    @Published var soundEnabled: Bool = false
    @Published var autoHideFullscreen: Bool = true
    @Published var fullClickThrough: Bool = false
    @Published var showBones: Bool = false
    @Published var dualCatEnabled: Bool = false
    @Published var partnerSkinOverride: String? = nil
    @Published var paused: Bool = false
    @Published var isInSelfPlay: Bool = false
    @Published var isInCornerShoo: Bool = false
    @Published var hasAccessibility: Bool = false
    @Published var hasInputMonitoring: Bool = false
    @Published var updateTag: String? = nil
    @Published var selectedTab: Int = 0
}

struct SettingsActions {
    var selectBuiltInSkin: (CatSkin) -> Void
    var selectCustomSkin: (CustomSkinEntry) -> Void
    var setAccessory: (CatAccessory) -> Void
    var setScale: (Double, Bool) -> Void
    var setPersonality: (CatPersonality) -> Void
    var setFollowMode: (FollowMode) -> Void
    var setPerchEnabled: (Bool) -> Void
    var setShooEnabled: (Bool) -> Void
    var setFatigueEnabled: (Bool) -> Void
    var setKeyboardEnabled: (Bool) -> Void
    var setSoundEnabled: (Bool) -> Void
    var setAutoHideFullscreen: (Bool) -> Void
    var setFullClickThrough: (Bool) -> Void
    var setShowBones: (Bool) -> Void
    var setDualCatEnabled: (Bool) -> Void
    var setPartnerSkin: (String?) -> Void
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
                VStack(alignment: .leading, spacing: 3) {
                    Text(headerTitle)
                        .font(.system(size: 18, weight: .bold))
                        .foregroundColor(uiInkPrimary)
                    Text(headerSubtitle)
                        .font(.system(size: 11.5))
                        .foregroundColor(uiInkMuted)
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

            modernCard(T("3D 配饰换装", "3D Accessories"), hint: model.isUsingCustomSkin ? T("3D 立体配饰仅对内置 3D 猫生效", "3D accessories apply to built-in 3D cats only") : T("上方小猫实时预览佩戴效果", "Preview updates live above")) {
                let items: [(CatAccessory, String, String)] = [
                    (.none, "nosign", T("裸猫", "None")),
                    (.bellCollar, "bell.fill", T("红铃铛", "Bell")),
                    (.scarf, "wind", T("薄荷围巾", "Scarf")),
                    (.sunglasses, "eyeglasses", T("飞行墨镜", "Shades")),
                    (.pinkBow, "gift.fill", T("樱花结", "Bow"))
                ]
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
                    HStack(spacing: 10) {
                        ForEach(0..<items.count, id: \.self) { i in
                            let item = items[i]
                            let sel = model.accessory == item.0
                            Button(action: { actions.setAccessory(item.0) }) {
                                VStack(spacing: 6) {
                                    Image(systemName: item.1)
                                        .font(.system(size: 14, weight: .semibold))
                                        .foregroundColor(sel ? .white : uiInkSecondary)
                                    Text(item.2)
                                        .font(.system(size: 11.5, weight: sel ? .semibold : .regular))
                                        .foregroundColor(sel ? .white : uiInkPrimary)
                                        .lineLimit(1)
                                }
                                .frame(maxWidth: .infinity)
                                .frame(height: 54)
                                .background(RoundedRectangle(cornerRadius: 10).fill(sel ? uiAccentInk : uiSurfaceSubtle))
                                .overlay(RoundedRectangle(cornerRadius: 10).stroke(sel ? uiAccentInk : uiBorderHairline.opacity(0.8), lineWidth: 1))
                            }
                            .buttonStyle(PlainButtonStyle())
                        }
                    }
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
                    toggleRow(T("喵叫与呼噜音效", "Meow & Purr Sound"), T("调节音量时喵叫，撸猫时温柔呼噜", "Meows on volume change and purrs when petted"), Binding(get: { model.soundEnabled }, set: { actions.setSoundEnabled($0) }))
                    Divider().background(uiRowDivider).padding(.vertical, 8)
                    toggleRow(T("完全鼠标穿透（绝不挡鼠标）", "Full Click-Through"), T("开启后全程不拦截点击与拖拽，保留跟随、摸头、打字、滚轮与喵叫", "Never blocks clicks or drags; keeps follow, petting, typing, scroll & meow"), Binding(get: { model.fullClickThrough }, set: { actions.setFullClickThrough($0) }))
                    Divider().background(uiRowDivider).padding(.vertical, 8)
                    toggleRow(T("全屏游戏 / 视频自动隐身", "Auto-Hide in Fullscreen"), T("全屏播放视频或游戏时自动藏起", "Automatically hides during fullscreen videos/games"), Binding(get: { model.autoHideFullscreen }, set: { actions.setAutoHideFullscreen($0) }))
                }
            }

            modernCard(T("双猫同屏陪伴", "Dual-Cat Companion")) {
                VStack(spacing: 12) {
                    toggleRow(T("开启第二只跟班小猫", "Enable Second Companion Cat"), T("跟班猫全程鼠标穿透并跟随主猫，不抢点击与拖拽", "Follower cat stays click-through and trails the main cat"), Binding(get: { model.dualCatEnabled }, set: { actions.setDualCatEnabled($0) }))
                    let opts: [(String?, String)] = [
                        (nil, T("自动配对", "Auto-Pair")),
                        (CatSkin.siamese.rawValue, T("副猫：暹罗", "Siamese")),
                        (CatSkin.darkTabby.rawValue, T("副猫：黑烟狸花", "Dark Tabby"))
                    ]
                    segmentedBar(
                        items: opts.map { $0.1 },
                        selectedIndex: opts.firstIndex { $0.0 == model.partnerSkinOverride } ?? 0
                    ) { idx in
                        actions.setPartnerSkin(opts[idx].0)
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
        VStack(alignment: .leading, spacing: 14) {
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
