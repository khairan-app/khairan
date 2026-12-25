// swift-tools-version:6.2
// Only to test on a Mac, without a phone, what needs none of it: `swift test`. The app and its widgets are built by the Xcode
// project.

import PackageDescription

let package = Package(
  name: "KhairanPhoneTests",
  defaultLocalization: "fr",
  platforms: [.macOS(.v15)],
  targets: [
    .target(name: "Glance", path: "gen/apple/Island", exclude: ["Assets.xcassets", "fr.lproj", "en.lproj"], sources: ["Glance.swift"]),
    .testTarget(name: "GlanceTests", dependencies: ["Glance"], path: "gen/apple/IslandTests"),
    .target(name: "Phone", path: "plugin/ios/Sources", sources: ["FileFetch.swift", "Languages.swift", "WidgetFolder.swift"], swiftSettings: [.swiftLanguageMode(.v5)]),
    .testTarget(name: "PhoneTests", dependencies: ["Phone"], path: "plugin/ios/Tests"),
    .target(name: "Wrist", path: "watch/apple/Wrist"),
    // The watch's screens, on a Mac without the watch's simulator.
    .executableTarget(name: "WristStage", dependencies: ["Wrist"], path: "watch/apple/Stage"),
    .testTarget(name: "WristTests", dependencies: ["Wrist"], path: "watch/apple/WristTests"),
  ]
)
