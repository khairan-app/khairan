// swift-tools-version:6.2
// Only to test what the widgets make of their file, on a Mac and without a phone: `swift test`. The app and its widgets are
// built by the Xcode project.

import PackageDescription

let package = Package(
  name: "KhairanWidgets",
  defaultLocalization: "fr",
  platforms: [.macOS(.v15)],
  targets: [
    .target(name: "Glance", path: "Island", exclude: ["Assets.xcassets", "fr.lproj", "en.lproj"], sources: ["Glance.swift"]),
    .testTarget(name: "GlanceTests", dependencies: ["Glance"], path: "IslandTests"),
  ]
)
