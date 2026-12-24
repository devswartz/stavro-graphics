// Stavro Graphics M0 for iPad: a SwiftUI shell with a native toolbar around
// the UIKit chart view (ChartUIView via ChartViewRepresentable).
//
// M9: Cmd+P on a hardware keyboard opens the in-app print preview (zoom
// + - 0, A toggles Letter/A4, Escape closes). The toolbar's Print button
// hands the page PDF to UIPrintInteractionController (printed at actual
// size: the PDF's MediaBox is the paper) and Export Page saves that PDF.
//
// M11: the toolbar adds Previous / card menu / Next and a zoom readout
// (tap for actual size), all from the command catalog; a hardware keyboard
// gets the catalog's UIKeyCommands from ChartUIView.

import StavroGraphicsKit
import SwiftUI
import UIKit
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
    @State private var exportName = "Stavro-Graphics-M0-ipad"

    var body: some View {
        NavigationStack {
            ChartViewRepresentable(model: model)
                .ignoresSafeArea(edges: .bottom)
                .navigationTitle("Stavro Graphics M0")
                .navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItemGroup(placement: .topBarLeading) {
                        NavigationControls(model: model)
                        InkControls(model: model)
                    }
                    ToolbarItemGroup(placement: .primaryAction) {
                        Button { model.zoomOut() } label: { Label("Zoom Out", systemImage: "minus.magnifyingglass") }
                        Button { model.run("view.zoom-actual") } label: {
                            Text("\(model.zoomPercent)%").monospacedDigit()
                        }
                        .accessibilityLabel("Zoom \(model.zoomPercent)%, Actual Size")
                        Button { model.toggleZoom() } label: { Label("Zoom (Z)", systemImage: "1.magnifyingglass") }
                        Button { model.zoomIn() } label: { Label("Zoom In", systemImage: "plus.magnifyingglass") }
                        Button {
                            if let url = model.exportPDF(), let data = try? Data(contentsOf: url) {
                                exported = PDFFile(data: data)
                                exportName = "Stavro-Graphics-M0-ipad"
                                showingExporter = true
                            }
                        } label: { Label("Export PDF", systemImage: "square.and.arrow.up") }
                        Button {
                            if let page = model.pagePDF() {
                                exported = PDFFile(data: page.data)
                                exportName = "Stavro-Graphics-M9-\(page.paper)-ipad"
                                showingExporter = true
                            }
                        } label: { Label("Export Page", systemImage: "doc.richtext") }
                        Button {
                            if let page = model.pagePDF() { printPage(page.data, paper: page.paper) }
                        } label: { Label("Print", systemImage: "printer") }
                    }
                    ToolbarItem(placement: .secondaryAction) { DeviceCheckButton() }
                }
                .overlay(alignment: .bottom) {
                    if let error = model.error {
                        Text(error).foregroundStyle(.red).padding().background(.thinMaterial)
                    }
                }
                .fileExporter(
                    isPresented: $showingExporter, document: exported, contentType: .pdf,
                    defaultFilename: exportName
                ) { _ in exported = nil }
        }
    }
}

/// M9 native printing (opt-in, beside the shared preview): the page PDF to
/// the system print panel. A PDF printing item prints page for page at its
/// own size; the printer's unprintable margins are the only change.
@MainActor
func printPage(_ data: Data, paper: String) {
    let controller = UIPrintInteractionController.shared
    let info = UIPrintInfo.printInfo()
    info.outputType = .general
    info.jobName = "Stavro Graphics M9 (\(paper))"
    controller.printInfo = info
    controller.printingItem = data
    controller.present(animated: true)
}

/// M11: Previous, a menu of the cards (from the command catalog) and Next.
struct NavigationControls: View {
    @ObservedObject var model: ChartModel

    var body: some View {
        Button { model.run("navigate.previous") } label: { Label("Previous Card", systemImage: "chevron.left") }
            .disabled(!model.canPrevious)
        Menu {
            ForEach(Catalog.cards, id: \.id) { c in
                Button { model.run(c.id) } label: {
                    if Catalog.cardCommand(model.card) == c.id {
                        Label(c.label, systemImage: "checkmark")
                    } else {
                        Text(c.label)
                    }
                }
            }
        } label: {
            Label(Catalog.info(Catalog.cardCommand(model.card))?.label ?? "Cards", systemImage: "rectangle.stack")
        }
        Button { model.run("navigate.next") } label: { Label("Next Card", systemImage: "chevron.right") }
            .disabled(!model.canNext)
    }
}

/// Native ink controls: tool, colour, width, smoothing, undo, redo, clear.
/// Apple Pencil always draws; a finger draws only with an ink tool.
struct InkControls: View {
    @ObservedObject var model: ChartModel

    private static let tools: [(InkTool, String, String)] = [
        (.select, "Select", "hand.point.up.left"),
        (.pen, "Pen", "pencil.tip"),
        (.highlighter, "Highlighter", "highlighter"),
        (.eraser, "Eraser", "eraser"),
    ]

    var body: some View {
        Picker("Tool", selection: Binding(get: { model.tool }, set: { model.setTool($0) })) {
            ForEach(Self.tools.indices, id: \.self) { i in
                Label(Self.tools[i].1, systemImage: Self.tools[i].2).tag(Self.tools[i].0)
            }
        }
        .pickerStyle(.segmented)
        Menu {
            ForEach(Array(model.palette.enumerated()), id: \.offset) { i, c in
                Button { model.setColor(c) } label: {
                    Label("Colour \(i + 1)", systemImage: model.color == c ? "checkmark.circle.fill" : "circle.fill")
                }
                .tint(swatch(c))
            }
        } label: {
            Label("Colour", systemImage: "circle.fill").foregroundStyle(model.color.map(swatch) ?? .primary)
        }
        Menu {
            ForEach(model.widths, id: \.self) { w in
                Button { model.setWidth(w) } label: {
                    Label(String(format: "%g pt", w), systemImage: model.width == w ? "checkmark" : "lineweight")
                }
            }
        } label: {
            Label("Width", systemImage: "lineweight")
        }
        Toggle(isOn: Binding(get: { model.smoothing }, set: { model.setSmoothing($0) })) {
            Label("Smoothing", systemImage: "scribble.variable")
        }
        Button { model.undo() } label: { Label("Undo", systemImage: "arrow.uturn.backward") }
            .disabled(!model.canUndo)
        Button { model.redo() } label: { Label("Redo", systemImage: "arrow.uturn.forward") }
            .disabled(!model.canRedo)
        Button(role: .destructive) { model.clearInk() } label: { Label("Clear", systemImage: "trash") }
    }

    private func swatch(_ c: InkColor) -> Color {
        Color(red: Double(c.r) / 255, green: Double(c.g) / 255, blue: Double(c.b) / 255)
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
