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
