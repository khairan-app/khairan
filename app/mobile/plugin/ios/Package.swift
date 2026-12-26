// swift-tools-version:6.2

import PackageDescription

let package = Package(
  name: "khairan-phone",
  platforms: [.iOS(.v26)],
  products: [
    .library(name: "khairan-phone", type: .static, targets: ["khairan-phone"])
  ],
  dependencies: [
    // Copied there by the build of the crate (build.rs).
    .package(name: "Tauri", path: "../.tauri/tauri-api")
  ],
  targets: [
    // Objective-C: a Swift target cannot hold it.
    .target(name: "KhairanCatcher", path: "Catcher"),
    .target(name: "khairan-phone", dependencies: ["KhairanCatcher", .byName(name: "Tauri")], path: "Sources")
  ],
  swiftLanguageModes: [.v5]
)
