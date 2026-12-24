// The camera, behind the page, and the QR codes it sees. The page leaves the place open and draws its frame over it.

import AVFoundation
import UIKit
import WebKit

@MainActor
final class CodeCamera: NSObject, AVCaptureMetadataOutputObjectsDelegate {
  private final class Preview: UIView {
    override class var layerClass: AnyClass { AVCaptureVideoPreviewLayer.self }
    var video: AVCaptureVideoPreviewLayer? { layer as? AVCaptureVideoPreviewLayer }
  }

  private var session: AVCaptureSession?
  private var preview: Preview?
  private var seen: ((String) -> Void)?
  /// Starting and stopping the camera takes a moment, that the screen must not wait for.
  private let aside = DispatchQueue(label: "khairan.camera")

  /// `granted`, `denied`, or `none`: there is no camera (the simulator).
  func start(behind page: WKWebView, seen: @escaping (String) -> Void) async -> String {
    guard let camera = AVCaptureDevice.default(for: .video) else { return "none" }
    guard await AVCaptureDevice.requestAccess(for: .video) else { return "denied" }
    stop()
    let session = AVCaptureSession()
    let codes = AVCaptureMetadataOutput()
    guard let input = try? AVCaptureDeviceInput(device: camera), session.canAddInput(input), session.canAddOutput(codes) else { return "none" }
    session.addInput(input)
    session.addOutput(codes)
    codes.setMetadataObjectsDelegate(self, queue: .main)
    codes.metadataObjectTypes = [.qr]
    let view = Preview(frame: page.frame)
    view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
    view.video?.session = session
    view.video?.videoGravity = .resizeAspectFill
    page.superview?.insertSubview(view, belowSubview: page)
    page.backgroundColor = .clear
    page.scrollView.backgroundColor = .clear
    self.session = session
    self.seen = seen
    preview = view
    nonisolated(unsafe) let started = session
    aside.async { started.startRunning() }
    return "granted"
  }

  func stop() {
    seen = nil
    if let session {
      nonisolated(unsafe) let stopped = session
      aside.async { stopped.stopRunning() }
    }
    session = nil
    if let page = preview?.superview?.subviews.compactMap({ $0 as? WKWebView }).first {
      page.backgroundColor = .systemBackground
    }
    preview?.removeFromSuperview()
    preview = nil
  }

  nonisolated func metadataOutput(_ output: AVCaptureMetadataOutput, didOutput found: [AVMetadataObject], from connection: AVCaptureConnection) {
    let texts = found.compactMap { ($0 as? AVMetadataMachineReadableCodeObject)?.stringValue }
    MainActor.assumeIsolated {
      for text in texts { seen?(text) }
    }
  }
}
