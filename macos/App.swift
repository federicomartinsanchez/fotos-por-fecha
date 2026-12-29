import SwiftUI
import AppKit

// Use the property wrapper with the standalone macOS Command Line Tools.
private typealias ViewState<T> = SwiftUI.State<T>

#if !UI_TEST
@main
struct FotosApp: App {
    @StateObject private var model = Organizer()
    var body: some Scene {
        Window("Fotos por Fecha", id: "organizador") {
            Content(model: model)
                .environment(\.locale, Locale(identifier: "es_ES"))
                .tint(Color.accentColor)
                .frame(minWidth: 820, minHeight: 535)
        }
        .defaultSize(width: 975, height: 630)
        .commands {
            CommandGroup(replacing: .newItem) {
                Button("Elegir carpeta…") { model.choose() }
                    .keyboardShortcut("o")
                    .disabled(model.busy != nil)
            }
        }
    }
}

#endif
struct Content: View {
    @ObservedObject var model: Organizer
    @ViewState private var dropping = false
    var body: some View {
        Group {
            if let operation = model.busy {
                VStack(spacing: 20) {
                    Image(systemName: "folder.fill").font(.system(size: 48)).foregroundStyle(.teal)
                    Text(model.stopping ? "Deteniendo…" : operation.title).font(.title2.bold())
                    let (done, total) = model.progress
                    if total > 0 {
                        ProgressView(value: Double(done), total: Double(total)).frame(width: 310)
                        Text("\(done) de \(total)").monospacedDigit()
                    } else {
                        ProgressView().controlSize(.small)
                        if case .scan = operation { Text("Archivos detectados: \(done)").monospacedDigit() }
                    }
                    if case .assign = operation { EmptyView() } else {
                        Button("Detener", action: model.cancel).disabled(model.stopping)
                    }
                }
            } else if let url = model.root {
                Preview(model: model, root: url)
            } else {
                Welcome(model: model, dropping: dropping)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Color(nsColor: .windowBackgroundColor))
        .overlay {
            if dropping {
                RoundedRectangle(cornerRadius: 16).stroke(.teal, lineWidth: 3).padding(10)
            }
        }
        .dropDestination(for: URL.self) { urls, _ in
            guard model.busy == nil, urls.count == 1, let url = urls.first, url.isFileURL else { return false }
            model.start(.scan(url))
            return true
        } isTargeted: { dropping = $0 && model.busy == nil }
        .alert("No se pudo analizar la carpeta", isPresented: Binding(
            get: { model.warning != nil }, set: { if !$0 { model.warning = nil } })) {
                Button("Aceptar") { model.warning = nil }
            } message: { Text(model.warning ?? "") }
    }
}

struct Welcome: View {
    @ObservedObject var model: Organizer
    let dropping: Bool
    var body: some View {
        VStack(spacing: 0) {
            Spacer()
            Image(nsImage: NSApp.applicationIconImage)
                .resizable().frame(width: 152, height: 152)
                .scaleEffect(dropping ? 1.1 : 1)
            Text("Ordena tus fotos y vídeos por fecha")
                .font(.system(size: 34, weight: .bold, design: .rounded))
                .padding(.top, 12)
            Text("Elige una carpeta del Mac o de un disco externo. Se revisarán\ntambién las subcarpetas para agrupar los archivos por año y mes.")
                .font(.system(size: 15)).foregroundStyle(.secondary)
                .multilineTextAlignment(.center).lineSpacing(4).padding(.top, 12)
            HStack(spacing: 11) {
                Label("Fotos", systemImage: "folder.fill")
                Image(systemName: "chevron.right").font(.caption2)
                Label("2024", systemImage: "folder.fill")
                Image(systemName: "chevron.right").font(.caption2)
                Label("03", systemImage: "folder.fill")
                Image(systemName: "chevron.right").font(.caption2)
                Label("Viaje.jpg", systemImage: "photo")
            }
            .labelStyle(PathLabel()).font(.system(size: 13, weight: .medium))
            .padding(.horizontal, 18).padding(.vertical, 11)
            .background(.primary.opacity(0.045), in: Capsule()).padding(.top, 22)
            Button(action: model.choose) {
                Label("Elegir carpeta…", systemImage: "folder.badge.plus")
                    .font(.system(size: 15, weight: .semibold)).padding(.horizontal, 18).padding(.vertical, 3)
            }
            .controlSize(.extraLarge).buttonStyle(.borderedProminent).tint(.teal).padding(.top, 32)
            Text(dropping ? "Suelta la carpeta para analizarla" : "O arrastra una carpeta a esta ventana")
                .foregroundStyle(.secondary).padding(.top, 11)
            Spacer()
            Label("Podrás revisar cada destino antes de mover los archivos.", systemImage: "eye")
                .foregroundStyle(.secondary).font(.callout).padding(.bottom, 25)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(LinearGradient(colors: [.teal.opacity(0.09), .clear], startPoint: .top, endPoint: .bottom))
    }
}

struct PathLabel: LabelStyle {
    func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: 5) { configuration.icon.foregroundStyle(.teal); configuration.title }
    }
}

struct Preview: View {
    @ObservedObject var model: Organizer
    let root: URL
    @ViewState private var confirm = false
    @ViewState private var manual = false

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 13) {
                Image(systemName: "folder.fill").font(.system(size: 32)).foregroundStyle(.teal)
                VStack(alignment: .leading, spacing: 3) {
                    Text(root.lastPathComponent).font(.title2.bold()).lineLimit(1)
                    Text(root.path).lineLimit(1).truncationMode(.middle).foregroundStyle(.secondary)
                }.help(root.path)
                Spacer()
                Button { model.start(.scan(root)) } label: { Image(systemName: "arrow.clockwise") }
                    .help("Volver a analizar y descartar las fechas manuales pendientes")
                Button("Cambiar carpeta…", action: model.choose)
            }.padding(.horizontal, 22).padding(.vertical, 16)
            Divider()
            HStack(spacing: 0) {
                sidebar.frame(width: 195)
                Divider()
                VStack(spacing: 0) {
                    HStack {
                        Picker("Organizar", selection: $model.media) {
                            ForEach(MediaFilter.allCases, id: \.self) { kind in
                                Text(kind.rawValue).tag(kind)
                            }
                        }.labelsHidden().pickerStyle(.segmented).frame(width: 212)
                        .help("Elige si quieres organizar fotos, vídeos o ambos")
                        Spacer()
                        HStack(spacing: 5) {
                            Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
                            TextField("Buscar por nombre o ruta", text: $model.search).textFieldStyle(.plain)
                            if !model.search.isEmpty {
                                Button { model.search = "" } label: { Image(systemName: "xmark.circle.fill") }
                                    .buttonStyle(.plain)
                            }
                        }.padding(7).frame(width: 220)
                        .background(.primary.opacity(0.05), in: RoundedRectangle(cornerRadius: 8))
                    }.padding(.horizontal, 16).padding(.vertical, 10)
                    Divider()
                    table
                    if model.filter == .undated || !model.editableSelection.isEmpty {
                        Divider()
                        HStack {
                            Text("Selecciona los archivos para asignarles un destino.").foregroundStyle(.secondary)
                            Spacer()
                            Button("Asignar año y mes…") { manual = true }.disabled(model.editableSelection.isEmpty)
                        }.padding(12)
                    }
                }.background(Color(nsColor: .controlBackgroundColor))
            }
            Divider()
            HStack(spacing: 14) {
                if let message = model.message {
                    Text(message).foregroundStyle(.secondary)
                } else {
                    Text(model.media == .videos ? "Selecciona un vídeo para ajustar su año y mes." :
                         "Los archivos sin fecha se quedarán en su ubicación actual.").foregroundStyle(.secondary)
                }
                Spacer()
                Button(model.moveTitle) { confirm = true }
                    .buttonStyle(.borderedProminent).controlSize(.large).tint(.teal).disabled(model.ready == 0)
            }.padding(.horizontal, 20).padding(.vertical, 14)
        }
        .onChange(of: model.media) { model.selection.removeAll(); model.message = nil }
        .onChange(of: model.search) { model.selection.removeAll() }
        .alert("¿Confirmas estos movimientos?", isPresented: $confirm) {
            Button("Cancelar", role: .cancel) {}
            Button("Mover", role: .destructive) { model.start(.move(model.media)) }
        } message: {
            Text("Fotos: \(model.ready - model.readyVideos) · Vídeos: \(model.readyVideos)\n\nSe moverán los archivos pendientes dentro de «\(root.lastPathComponent)», aunque la búsqueda o el filtro de estado los oculten. Se crearán carpetas por año y mes. No se sobrescribirán archivos. Este cambio no se puede deshacer desde la app.")
        }
        .sheet(isPresented: $manual) { ManualDate(model: model) }
    }

    var sidebar: some View {
        VStack(alignment: .leading, spacing: 5) {
            Text("Resumen").font(.callout.bold()).foregroundStyle(.secondary).padding(.leading, 9).padding(.bottom, 4)
            filterButton(nil)
            ForEach(Status.allCases, id: \.self) { status in
                if status != .moved || model.counts[status] != nil { filterButton(status) }
            }
            Spacer()
            Button { NSWorkspace.shared.open(root) } label: {
                Label("Ver en Finder", systemImage: "folder")
            }.buttonStyle(.plain).padding(9)
        }.padding(12)
    }

    func filterButton(_ status: Status?) -> some View {
        let active = status == model.filter
        return Button {
            model.selection.removeAll()
            model.filter = status
        } label: {
            HStack {
                Image(systemName: status?.symbol ?? "photo.on.rectangle")
                    .foregroundStyle(status?.color ?? .teal).frame(width: 16)
                Text(status?.title ?? "Todos")
                Spacer()
                Text(String(status.map { model.counts[$0, default: 0] } ?? model.mediaCount))
                    .monospacedDigit().foregroundStyle(.secondary)
            }
            .padding(9).background(active ? Color.teal.opacity(0.15) : .clear, in: RoundedRectangle(cornerRadius: 8))
            .contentShape(Rectangle())
        }.buttonStyle(.plain)
    }

    var table: some View {
        let rows = model.visible
        return Table(rows, selection: $model.selection) {
            TableColumn("Archivo original") { row in
                VStack(alignment: .leading, spacing: 3) {
                    Label(row.filename, systemImage: row.isVideo ? "video.fill" : "photo")
                        .labelStyle(PathLabel()).fontWeight(.medium).truncationMode(.middle)
                    Text(row.folder.isEmpty ? "Carpeta principal" : row.folder)
                        .font(.caption).foregroundStyle(.secondary).truncationMode(.middle)
                }.lineLimit(1).padding(.vertical, 6).help(row.source)
            }.width(min: 155, ideal: 220)
            TableColumn("Destino") { row in
                if row.target.isEmpty {
                    Text("—").foregroundStyle(.secondary)
                } else {
                    VStack(alignment: .leading, spacing: 3) {
                        Label(row.destination, systemImage: "folder.fill").labelStyle(PathLabel())
                        Text((row.target as NSString).lastPathComponent).font(.caption)
                            .foregroundStyle(.secondary).truncationMode(.middle)
                    }.lineLimit(1).help(row.target)
                }
            }.width(min: 130, ideal: 180)
            TableColumn("Estado") { row in
                VStack(alignment: .leading, spacing: 3) {
                    Label(row.status.title, systemImage: row.status.symbol).foregroundStyle(row.status.color)
                    Text(row.note).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                }.help(row.note)
            }.width(min: 140, ideal: 185)
        }
        .contextMenu(forSelectionType: Int.self) { ids in
            if let id = ids.first, model.items.indices.contains(id) {
                Button("Mostrar en Finder") { model.reveal(model.items[id]) }
            }
        } primaryAction: { ids in
            if let id = ids.first, model.items.indices.contains(id) { model.reveal(model.items[id]) }
        }
        .overlay {
            if rows.isEmpty {
                ContentUnavailableView(model.items.isEmpty ? "No se encontraron fotos ni vídeos" : "Sin resultados",
                    systemImage: "photo.on.rectangle",
                    description: Text(model.items.isEmpty ? "Prueba con otra carpeta." : "Cambia el filtro o la búsqueda."))
            }
        }
    }
}

struct ManualDate: View {
    @ObservedObject var model: Organizer
    @Environment(\.dismiss) var dismiss
    @ViewState private var year = Calendar.current.component(.year, from: Date())
    @ViewState private var month = 1
    let months = ["Enero","Febrero","Marzo","Abril","Mayo","Junio","Julio","Agosto","Septiembre","Octubre","Noviembre","Diciembre"]
    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("Asignar año y mes").font(.title2.bold())
            Text("Archivos seleccionados: \(model.editableSelection.count). Esta elección solo cambia el destino en la vista previa.")
                .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            Picker("Año", selection: $year) {
                ForEach((1800...max(2100, year)).reversed(), id: \.self) { value in Text(String(value)).tag(value) }
            }
            Picker("Mes", selection: $month) {
                ForEach(1...12, id: \.self) { value in Text(months[value - 1]).tag(value) }
            }
            HStack {
                Spacer()
                Button("Cancelar") { dismiss() }.keyboardShortcut(.cancelAction)
                Button("Asignar") {
                    let ids = model.editableSelection
                    dismiss()
                    model.start(.assign(ids, year, month))
                }.keyboardShortcut(.defaultAction)
            }
        }.padding(24).frame(width: 370)
    }
}
