// The device benchmark on an iPad (docs/DEVICE-RESULTS.md): a toolbar
// button runs the M10 suite and the M11 open/close loop on this device,
// then shows the numbers and saves the JSON report.

import StavroGraphicsKit
import SwiftUI
import UIKit
import UniformTypeIdentifiers

struct DeviceCheckButton: View {
    @State private var asking = false
    @State private var report: DeviceReport?

    var body: some View {
        Button { asking = true } label: { Label("Device Check", systemImage: "gauge.with.dots.needle.67percent") }
            .alert("Device Check", isPresented: $asking) {
                Button("Start") { DeviceCheckRun.start { report = DeviceReport(json: $0) } }
                Button("Cancel", role: .cancel) {}
            } message: {
                Text("Measures drawing speed and memory. It takes a minute or more and the app does not respond until it is done. Keep it in front, plugged in, with Low Power Mode off.")
            }
            .sheet(item: $report) { DeviceReportView(report: $0) }
    }
}

struct DeviceReport: Identifiable {
    let id = UUID()
    let json: String
}

struct DeviceReportView: View {
    let report: DeviceReport
    @Environment(\.dismiss) private var dismiss
    @State private var saving = false

    var body: some View {
        NavigationStack {
            List {
                Section(PerfCheck.passed(report.json) ? "Every budget met" : "Something missed its budget") {
                    ForEach(Array(DeviceCheck.lines(report.json).enumerated()), id: \.offset) { _, line in
                        Text(line).font(.callout.monospaced())
                    }
                }
            }
            .navigationTitle("Device Check")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Done") { dismiss() } }
                ToolbarItem(placement: .primaryAction) { Button("Save Report") { saving = true } }
            }
            .fileExporter(
                isPresented: $saving, document: JSONFile(data: Data(report.json.utf8)),
                contentType: .json, defaultFilename: "device-check-ipados"
            ) { _ in }
        }
    }
}

@MainActor
enum DeviceCheckRun {
    /// Runs on a cover over the whole window. A timer starts it, not a task
    /// or the main queue: work the views put on the main queue must still
    /// run between the open/close cycles.
    static func start(_ done: @escaping @MainActor (String) -> Void) {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        guard let window = scenes.flatMap(\.windows).first(where: \.isKeyWindow) else { return }
        let cover = UIView(frame: window.bounds)
        cover.backgroundColor = .systemBackground
        window.addSubview(cover)
        UIApplication.shared.isIdleTimerDisabled = true
        Timer.scheduledTimer(withTimeInterval: 0.5, repeats: false) { _ in
            MainActor.assumeIsolated {
                let report = DeviceCheck.run(in: cover)
                UIApplication.shared.isIdleTimerDisabled = false
                cover.removeFromSuperview()
                done(report)
            }
        }
    }
}

struct JSONFile: FileDocument {
    static var readableContentTypes: [UTType] { [.json] }
    var data: Data

    init(data: Data) { self.data = data }

    init(configuration: ReadConfiguration) throws {
        data = configuration.file.regularFileContents ?? Data()
    }

    func fileWrapper(configuration: WriteConfiguration) throws -> FileWrapper {
        FileWrapper(regularFileWithContents: data)
    }
}
