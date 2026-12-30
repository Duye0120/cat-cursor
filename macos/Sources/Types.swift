import Foundation

enum CatSkin: String, CaseIterable {
    case siamese
    case darkTabby
}

enum CatAccessory: String, CaseIterable {
    case none = "None"
    case bellCollar = "BellCollar"
    case scarf = "Scarf"
    case sunglasses = "Sunglasses"
    case pinkBow = "PinkBow"
    case tangerine = "Tangerine"
    case crown = "Crown"
    case headphones = "Headphones"

    var fishPrice: Int {
        switch self {
        case .tangerine: return 8
        case .crown: return 15
        case .headphones: return 20
        default: return 0
        }
    }

    var isFreeByDefault: Bool {
        fishPrice == 0
    }
}

enum CatState {
    case idle
    case walk
    case run
    case sit
    case loading
    case lieDown
    case sleep
    case wakeUp
    case leftPaw
    case rightPaw
    case bothPaws
    case drag
    case roll
    case meow
    case purr
    case spinAndFall
    case stretch
    case typing
    case tired
    case pounceCrouch
    case pounceLeap
    case carried
    case falling
    case flingAirborne
    case flingLandCrouch
    case flingAngryDash
    case flingBite
    case windowPeek
    case butterfly
    case lickTreat
}

enum FollowMode: String {
    case yarnChase = "YarnChase"
    case snappy = "Snappy"
    case instantLock = "InstantLock"
    case chase = "Chase"
}

enum CatPersonality: String, CaseIterable {
    case curious = "Curious"
    case aloof = "Aloof"
    case clingy = "Clingy"
    case lazy = "Lazy"
    case chaotic = "Chaotic"
}

enum CatBedSkin: String, CaseIterable {
    case cloudCushion = "CloudCushion"
    case woodTent = "WoodTent"
    case fruitJelly = "FruitJelly"
    case catTree = "CatTree"

    var legacyIniName: String {
        rawValue
    }

    var displayName: String {
        switch self {
        case .cloudCushion: return "奶油云朵软垫窝"
        case .woodTent: return "日式暖木小帐篷"
        case .fruitJelly: return "软糯大橘子窝"
        case .catTree: return "迷你双层猫爬架"
        }
    }

    func localizedDisplayName(isChinese: Bool) -> String {
        if isChinese { return displayName }
        switch self {
        case .cloudCushion: return "Cloud Cushion"
        case .woodTent: return "Wood Tent"
        case .fruitJelly: return "Citrus Jelly Bed"
        case .catTree: return "Mini Cat Tree"
        }
    }

    var shortTitle: String {
        switch self {
        case .cloudCushion: return "云朵软垫"
        case .woodTent: return "暖木帐篷"
        case .fruitJelly: return "大橘子窝"
        case .catTree: return "双层爬架"
        }
    }

    func localizedShortTitle(isChinese: Bool) -> String {
        if isChinese { return shortTitle }
        switch self {
        case .cloudCushion: return "Cloud"
        case .woodTent: return "Tent"
        case .fruitJelly: return "Citrus"
        case .catTree: return "Cat Tree"
        }
    }

    var iconEmoji: String {
        switch self {
        case .cloudCushion: return "☁️"
        case .woodTent: return "⛺"
        case .fruitJelly: return "🍊"
        case .catTree: return "🌳"
        }
    }

    var fishPrice: Int {
        switch self {
        case .cloudCushion: return 0
        case .woodTent: return 10
        case .fruitJelly: return 14
        case .catTree: return 20
        }
    }

    var isFreeByDefault: Bool {
        fishPrice == 0
    }
}

enum CatBedLayout: String, CaseIterable {
    case auto = "auto"
    case single = "single"
    case double = "double"
}
