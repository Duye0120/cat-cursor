import Cocoa
import CoreAudio

// MARK: - Procedural Cute Cat Sound Synthesizer (Formant-Filtered Meow & Soft Purr)

final class CatSound {
    static let shared = CatSound()

    private var meowPresets: [Data] = []
    private var purrData: Data?
    private var lastMeowTime: TimeInterval = 0
    private var lastPurrTime: TimeInterval = 0
    private var activeSounds: [NSSound] = []

    private init() {
        let pitches: [Float] = [500, 565, 635, 705, 780]
        let durs: [Float] = [0.34, 0.36, 0.38, 0.40, 0.42]
        for i in 0..<pitches.count {
            meowPresets.append(Self.synthesizeMeow(baseHz: pitches[i], durationSec: durs[i]))
        }
        purrData = Self.synthesizePurr(durationSec: 0.48)
    }

    func playMeow(volumeScalar: Float, customWavURL: URL? = nil) {
        let now = CACurrentMediaTime()
        if now - lastMeowTime < 0.24 { return }
        lastMeowTime = now

        if let url = customWavURL, FileManager.default.fileExists(atPath: url.path) {
            play(url: url)
            return
        }
        let idx = max(0, min(meowPresets.count - 1, Int((volumeScalar * Float(meowPresets.count - 1)).rounded())))
        play(data: meowPresets[idx])
    }

    func playPurr() {
        let now = CACurrentMediaTime()
        if now - lastPurrTime < 0.65 { return }
        lastPurrTime = now
        if let data = purrData {
            play(data: data)
        }
    }

    private func play(url: URL) {
        DispatchQueue.main.async {
            if let s = NSSound(contentsOf: url, byReference: false) {
                self.startSound(s)
            }
        }
    }

    private func play(data: Data) {
        DispatchQueue.main.async {
            if let s = NSSound(data: data) {
                self.startSound(s)
            }
        }
    }

    private func startSound(_ sound: NSSound) {
        activeSounds.removeAll { !$0.isPlaying }
        sound.volume = 0.65
        sound.play()
        activeSounds.append(sound)
    }

    private static func synthesizeMeow(baseHz: Float, durationSec: Float) -> Data {
        let sr = 22050
        let n = Int(Float(sr) * durationSec)
        var samples = [Int16](repeating: 0, count: n)
        var phase: Double = 0
        var lp: Double = 0

        for i in 0..<n {
            let t = Double(i) / Double(max(1, n - 1))
            let contour: Double
            if t < 0.16 {
                contour = 0.86 + 0.14 * (t / 0.16)
            } else if t < 0.45 {
                contour = 1.0 + 0.22 * sin(((t - 0.16) / 0.29) * .pi * 0.5)
            } else {
                let u = (t - 0.45) / 0.55
                contour = 1.22 - 0.46 * (u * u)
            }
            let freq = Double(baseHz) * contour + 10.0 * sin(2.0 * .pi * 5.8 * Double(i) / Double(sr))
            phase += 2.0 * .pi * freq / Double(sr)

            let raw = 0.58 * sin(phase) + 0.26 * sin(2.0 * phase) + 0.12 * sin(3.0 * phase) + 0.05 * sin(4.0 * phase)
            let attack = min(1.0, t / 0.09)
            let release = min(1.0, (1.0 - t) / 0.26)
            let env = attack * release * (0.75 + 0.25 * sin(t * .pi))

            lp += 0.28 * (raw - lp)
            let v = max(-1.0, min(1.0, lp * env * 0.52))
            samples[i] = Int16(v * 32767.0)
        }
        return encodeWav(samples: samples, sampleRate: sr)
    }

    private static func synthesizePurr(durationSec: Float) -> Data {
        let sr = 22050
        let n = Int(Float(sr) * durationSec)
        var samples = [Int16](repeating: 0, count: n)
        for i in 0..<n {
            let sec = Double(i) / Double(sr)
            let t = Double(i) / Double(max(1, n - 1))
            let mod = 0.5 + 0.5 * sin(2.0 * .pi * 26.0 * sec)
            let tone = sin(2.0 * .pi * 54.0 * sec) * 0.65 + sin(2.0 * .pi * 108.0 * sec) * 0.35
            let env = min(1.0, t / 0.18) * min(1.0, (1.0 - t) / 0.25)
            let v = max(-1.0, min(1.0, tone * mod * env * 0.28))
            samples[i] = Int16(v * 32767.0)
        }
        return encodeWav(samples: samples, sampleRate: sr)
    }

    private static func encodeWav(samples: [Int16], sampleRate: Int) -> Data {
        let dataSize = UInt32(samples.count * 2)
        var data = Data(capacity: 44 + Int(dataSize))

        func appendU32(_ v: UInt32) {
            var le = v.littleEndian
            withUnsafeBytes(of: &le) { data.append(contentsOf: $0) }
        }
        func appendU16(_ v: UInt16) {
            var le = v.littleEndian
            withUnsafeBytes(of: &le) { data.append(contentsOf: $0) }
        }

        data.append(contentsOf: "RIFF".utf8)
        appendU32(36 + dataSize)
        data.append(contentsOf: "WAVE".utf8)
        data.append(contentsOf: "fmt ".utf8)
        appendU32(16)
        appendU16(1) // PCM
        appendU16(1) // mono
        appendU32(UInt32(sampleRate))
        appendU32(UInt32(sampleRate * 2))
        appendU16(2)
        appendU16(16)
        data.append(contentsOf: "data".utf8)
        appendU32(dataSize)

        samples.withUnsafeBufferPointer { ptr in
            data.append(UnsafeBufferPointer(start: UnsafeRawPointer(ptr.baseAddress!).assumingMemoryBound(to: UInt8.self), count: Int(dataSize)))
        }
        return data
    }
}

// MARK: - macOS CoreAudio Master Volume Watcher

final class VolumeWatcher {
    var onVolumeChanged: ((Float) -> Void)?
    private var lastVolume: Float = -1

    func poll() {
        guard let v = Self.readDefaultOutputVolume() else { return }
        if lastVolume < 0 {
            lastVolume = v
            return
        }
        if abs(v - lastVolume) > 0.008 {
            lastVolume = v
            onVolumeChanged?(v)
        }
    }

    static func readDefaultOutputVolume() -> Float? {
        var deviceID = AudioDeviceID(kAudioObjectUnknown)
        var size = UInt32(MemoryLayout<AudioDeviceID>.size)
        var addr = AudioObjectPropertyAddress(
            mSelector: kAudioHardwarePropertyDefaultOutputDevice,
            mScope: kAudioObjectPropertyScopeGlobal,
            mElement: AudioObjectPropertyElement(0)
        )
        let status = AudioObjectGetPropertyData(AudioObjectID(kAudioObjectSystemObject), &addr, 0, nil, &size, &deviceID)
        if status != noErr || deviceID == kAudioObjectUnknown { return nil }

        // Try master channel (0), then left channel (1)
        for ch: UInt32 in [0, 1] {
            var vol: Float32 = 0
            var volSize = UInt32(MemoryLayout<Float32>.size)
            var volAddr = AudioObjectPropertyAddress(
                mSelector: kAudioDevicePropertyVolumeScalar,
                mScope: kAudioDevicePropertyScopeOutput,
                mElement: ch
            )
            if AudioObjectHasProperty(deviceID, &volAddr) {
                let s = AudioObjectGetPropertyData(deviceID, &volAddr, 0, nil, &volSize, &vol)
                if s == noErr { return max(0, min(1, Float(vol))) }
            }
        }
        return nil
    }
}

// MARK: - Zero-Permission CoreAudio Output Playing Watcher (Music Vibe)
// Strictly uses kAudioHardwarePropertyDefaultOutputDevice +
// kAudioDevicePropertyDeviceIsRunningSomewhere (0 screen recording / 0 mic access)

final class MusicOutputWatcher {
    private let queue = DispatchQueue(label: "catcursor.music.watcher", qos: .utility)
    private let lock = NSLock()
    private var cachedRunning: Bool = false
    private var lastPollTime: TimeInterval = -1
    private var probeInFlight: Bool = false

    var isOutputRunning: Bool {
        lock.lock()
        let val = cachedRunning
        lock.unlock()
        return val
    }

    func poll(now: TimeInterval) {
        lock.lock()
        let shouldProbe = !probeInFlight && (lastPollTime < 0 || (now - lastPollTime) >= 0.15)
        if shouldProbe {
            probeInFlight = true
            lastPollTime = now
        }
        lock.unlock()

        guard shouldProbe else { return }
        queue.async { [weak self] in
            let running = Self.queryDefaultOutputRunning()
            guard let self = self else { return }
            self.lock.lock()
            self.cachedRunning = running
            self.probeInFlight = false
            self.lock.unlock()
        }
    }

    private static func queryDefaultOutputRunning() -> Bool {
        var deviceID = AudioDeviceID(kAudioObjectUnknown)
        var size = UInt32(MemoryLayout<AudioDeviceID>.size)
        var addr = AudioObjectPropertyAddress(
            mSelector: kAudioHardwarePropertyDefaultOutputDevice,
            mScope: kAudioObjectPropertyScopeGlobal,
            mElement: AudioObjectPropertyElement(0)
        )
        let status = AudioObjectGetPropertyData(
            AudioObjectID(kAudioObjectSystemObject),
            &addr,
            0,
            nil,
            &size,
            &deviceID
        )
        if status != noErr || deviceID == kAudioObjectUnknown {
            return false
        }

        var isRunning: UInt32 = 0
        var runSize = UInt32(MemoryLayout<UInt32>.size)
        var runAddr = AudioObjectPropertyAddress(
            mSelector: kAudioDevicePropertyDeviceIsRunningSomewhere,
            mScope: kAudioObjectPropertyScopeGlobal,
            mElement: AudioObjectPropertyElement(0)
        )
        if !AudioObjectHasProperty(deviceID, &runAddr) {
            runAddr.mScope = kAudioObjectPropertyScopeOutput
            guard AudioObjectHasProperty(deviceID, &runAddr) else {
                return false
            }
        }
        let runStatus = AudioObjectGetPropertyData(deviceID, &runAddr, 0, nil, &runSize, &isRunning)
        if runStatus != noErr {
            return false
        }
        return isRunning != 0
    }
}
