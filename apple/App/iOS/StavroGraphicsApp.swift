// Stavro Graphics M0 for iPad: a SwiftUI shell with a native toolbar around
// the UIKit chart view (ChartUIView via ChartViewRepresentable).

import StavroGraphicsKit
import SwiftUI
import UniformTypeIdentifiers

@main
struct StavroGraphicsApp: App {
    @StateObject private var model = ChartModel(page: .ipadPortrait)

    var body: some Scene {
        WindowGroup {
            ContentView(model: model)
        }
    }
}

struct ContentView: View {
    @ObservedObject var model: ChartModel
    @State private var exported: PDFFile?
    @State private var showingExporter = false

    var body: some View {
        NavigationStack {
            ChartViewRepresentable(model: model)
                .ignoresSafeArea(edges: .bottom)
                .navigationTitle("Stavro Graphics M0")
                .navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItemGroup(placement: .primaryAction) {
                        Button { model.zoomOut() } label: { Label("Zoom Out", systemImage: "minus.magnifyingglass") }
                        Button { model.toggleZoom() } label: { Label("Zoom (Z)", systemImage: "1.magnifyingglass") }
                        Button { model.zoomIn() } label: { Label("Zoom In", systemImage: "plus.magnifyingglass") }
                        Button {
                            if let url = model.exportPDF(), let data = try? Data(contentsOf: url) {
                                exported = PDFFile(data: data)
                                showingExporter = true
                            }
                        } label: { Label("Export PDF", systemImage: "square.and.arrow.up") }
                    }
                }
                .overlay(alignment: .bottom) {
                    if let error = model.error {
                        Text(error).foregroundStyle(.red).padding().background(.thinMaterial)
                    }
                }
                .fileExporter(
                    isPresented: $showingExporter, document: exported, contentType: .pdf,
                    defaultFilename: "Stavro-Graphics-M0-ipad"
                ) { _ in exported = nil }
        }
    }
}

struct PDFFile: FileDocument {
    static var readableContentTypes: [UTType] { [.pdf] }
    var data: Data

    init(data: Data) { self.data = data }

    init(configuration: ReadConfiguration) throws {
        data = configuration.file.regularFileContents ?? Data()
    }

    func fileWrapper(configuration: WriteConfiguration) throws -> FileWrapper {
        FileWrapper(regularFileWithContents: data)
    }
}
