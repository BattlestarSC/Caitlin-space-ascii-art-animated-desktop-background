// Expands the animated-space-background daemon's character grid to full resolution on the
// GPU. The daemon (`animated-space-background run --role export`, started automatically
// on KDE) publishes into $XDG_RUNTIME_DIR/animated-space-background/grid/:
//   atlas-WxH.png        glyph coverage tiles + layout metadata (row 0)
//   grid-WxH-SEQ.png     2 pixels per cell: colour, (glyph*16, boost, 0)
// A new grid file appears only when the picture changes; the directory is
// watched (inotify via FolderListModel). Only while nothing is live does a
// timer re-point the models every 3 s (see rescanSuffix).
import QtQuick
import QtCore
import Qt.labs.folderlistmodel

Item {
    id: view

    property real pixelRatio: 1.0
    readonly property int pixelWidth: Math.round(width * pixelRatio)
    readonly property int pixelHeight: Math.round(height * pixelRatio)
    property url gridDir: StandardPaths.writableLocation(StandardPaths.RuntimeLocation) + "/animated-space-background/grid"
    // FolderListModel cannot watch a folder that does not exist yet, and
    // never notices it appearing. That is the normal case at login
    // ($XDG_RUNTIME_DIR starts empty and Plasma loads the wallpaper before
    // autostart runs the daemon) and right after `animated-space-background enable`.
    // So while nothing is live, the models' folder alternates between two
    // spellings of the same path, which makes each one list and watch it
    // again.
    property string rescanSuffix: ""
    readonly property url watchDir: gridDir + rescanSuffix
    property url fallbackSource: Qt.resolvedUrl("../images/fallback.png")
    property string sizeTag: ""
    // The atlas's modification time: it is rewritten in place when the font
    // or font_scale changes, and the changed URL makes Image reload it.
    property string atlasStamp: ""
    readonly property bool live: sizeTag !== "" && atlas.status === Image.Ready && grid.status === Image.Ready

    // Quasar crust, then the static artwork until the daemon publishes.
    Rectangle {
        anchors.fill: parent
        color: "#0F0E14"
    }
    Image {
        anchors.fill: parent
        source: view.live ? "" : view.fallbackSource
        fillMode: Image.PreserveAspectCrop
        asynchronous: true
        visible: !view.live
    }

    // Pick the published size closest to this screen (exact match normally).
    function pickSize() {
        let best = "";
        let stamp = "";
        let bestScore = 1e18;
        for (let i = 0; i < atlases.count; ++i) {
            const name = atlases.get(i, "fileName");
            const m = /^atlas-(\d+)x(\d+)\.png$/.exec(name);
            if (!m)
                continue;
            const w = parseInt(m[1]), h = parseInt(m[2]);
            const score = Math.abs(w - pixelWidth) + Math.abs(h - pixelHeight);
            if (score < bestScore) {
                bestScore = score;
                best = m[1] + "x" + m[2];
                const t = atlases.get(i, "fileModified");
                stamp = t ? String(t.getTime()) : "";
            }
        }
        // Stamp first, so the atlas URL changes once, not twice.
        if (stamp !== atlasStamp)
            atlasStamp = stamp;
        if (best !== sizeTag)
            sizeTag = best;
    }

    function refreshGrid() {
        if (grids.count > 0) {
            const url = grids.get(0, "fileUrl");
            if (url !== grid.source)
                grid.source = url;
        }
    }

    onPixelWidthChanged: pickSize()
    onPixelHeightChanged: pickSize()

    FolderListModel {
        id: atlases
        folder: view.watchDir
        nameFilters: ["atlas-*.png"]
        showDirs: false
        onStatusChanged: view.pickSize()
        onCountChanged: view.pickSize()
    }

    Connections {
        target: atlases
        function onRowsInserted() { view.pickSize(); }
        function onModelReset() { view.pickSize(); }
        function onDataChanged() { view.pickSize(); }
    }

    FolderListModel {
        id: grids
        folder: view.watchDir
        nameFilters: view.sizeTag !== "" ? ["grid-" + view.sizeTag + "-*.png"] : ["-"]
        showDirs: false
        sortField: FolderListModel.Name
        sortReversed: true
        onStatusChanged: view.refreshGrid()
        onCountChanged: view.refreshGrid()
    }
    // The file count usually stays at 2 (one added, one removed), so also
    // follow row insertions and resets.
    Connections {
        target: grids
        function onRowsInserted() { view.refreshGrid(); }
        function onModelReset() { view.refreshGrid(); }
        function onDataChanged() { view.refreshGrid(); }
    }

    Timer {
        id: rescan
        interval: 3000
        repeat: true
        running: !view.live
        onTriggered: view.rescanSuffix = view.rescanSuffix === "" ? "/" : ""
    }

    Image {
        id: atlas
        visible: false
        cache: false
        smooth: false
        mipmap: false
        source: view.sizeTag !== "" && view.atlasStamp !== "" ? view.gridDir + "/atlas-" + view.sizeTag + ".png?v=" + view.atlasStamp : ""
    }
    Image {
        id: grid
        visible: false
        cache: false
        smooth: false
        mipmap: false
        asynchronous: false
    }

    ShaderEffect {
        anchors.fill: parent
        visible: view.live
        blending: false
        property variant gridTex: grid
        property variant atlasTex: atlas
        fragmentShader: Qt.resolvedUrl("../shaders/ascii.frag.qsb")
    }
}
