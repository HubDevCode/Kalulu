import AVFoundation

/// La fotocamera: ogni immagine va a Rust, che la mostra e ci cerca il codice.
final class Eye: NSObject, AVCaptureVideoDataOutputSampleBufferDelegate, @unchecked Sendable {
    static let shared = Eye()
    private let hand = DispatchQueue(label: "kalulu.fotocamera")
    private var session: AVCaptureSession?
    private var camera: AVCaptureDevice?

    func open() {
        hand.async { [self] in
            end()
            let session = AVCaptureSession()
            let output = AVCaptureVideoDataOutput()
            guard let camera = AVCaptureDevice.default(.builtInWideAngleCamera, for: .video, position: .back), let input = try? AVCaptureDeviceInput(device: camera),
                  session.canAddInput(input), session.canAddOutput(output) else { return Bridge.tell("eye", "failed") }
            session.beginConfiguration()
            // Basta per leggere e resta fluida.
            session.sessionPreset = .hd1280x720
            // L'audio è della musica: la fotocamera non lo tocca.
            session.automaticallyConfiguresApplicationAudioSession = false
            session.addInput(input)
            output.videoSettings = [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_420YpCbCr8BiPlanarFullRange]
            output.alwaysDiscardsLateVideoFrames = true
            output.setSampleBufferDelegate(self, queue: hand)
            session.addOutput(output)
            // iOS la dà già dritta.
            if let line = output.connection(with: .video), line.isVideoRotationAngleSupported(90) { line.videoRotationAngle = 90 }
            session.commitConfiguration()
            if (try? camera.lockForConfiguration()) != nil {
                if camera.isFocusModeSupported(.continuousAutoFocus) { camera.focusMode = .continuousAutoFocus }
                camera.unlockForConfiguration()
            }
            session.startRunning()
            (self.session, self.camera) = (session, camera)
            Bridge.tell("eye", session.isRunning ? (camera.hasTorch ? "torch" : "open") : "failed")
        }
    }

    func light(_ on: Bool) {
        hand.async { [self] in
            guard let camera, camera.hasTorch, (try? camera.lockForConfiguration()) != nil else { return }
            camera.torchMode = on ? .on : .off
            camera.unlockForConfiguration()
        }
    }

    func close() { hand.async { self.end() } }

    private func end() {
        session?.stopRunning()
        (session, camera) = (nil, nil)
    }

    func captureOutput(_ output: AVCaptureOutput, didOutput sample: CMSampleBuffer, from line: AVCaptureConnection) {
        guard let image = CMSampleBufferGetImageBuffer(sample), CVPixelBufferGetPlaneCount(image) == 2 else { return }
        CVPixelBufferLockBaseAddress(image, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(image, .readOnly) }
        guard let y = CVPixelBufferGetBaseAddressOfPlane(image, 0), let uv = CVPixelBufferGetBaseAddressOfPlane(image, 1) else { return }
        let (row, uvRow) = (CVPixelBufferGetBytesPerRowOfPlane(image, 0), CVPixelBufferGetBytesPerRowOfPlane(image, 1))
        let height = CVPixelBufferGetHeightOfPlane(image, 0)
        kalulu_frame(y.assumingMemoryBound(to: UInt8.self), row * height, row, uv.assumingMemoryBound(to: UInt8.self), uvRow * CVPixelBufferGetHeightOfPlane(image, 1), uvRow, CVPixelBufferGetWidthOfPlane(image, 0), height, 0)
    }
}
