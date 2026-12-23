// swift-tools-version:5.10
// A clean project that uses the unzipped Swift package beside it.
// packaging/swift-consumer.sh puts both in a folder outside this repository.
import PackageDescription

let kit: Target.Dependency = .product(name: "StavroGraphicsKit", package: "StavroGraphicsKit")

let package = Package(
    name: "Consumer",
    platforms: [.macOS(.v14), .iOS(.v17)],
    products: [.library(name: "PadConsumer", targets: ["PadConsumer"])],
    dependencies: [.package(path: "../StavroGraphicsKit")],
    targets: [
        .executableTarget(name: "consumer", dependencies: [kit]),
        .target(name: "PadConsumer", dependencies: [kit]),
    ]
)
