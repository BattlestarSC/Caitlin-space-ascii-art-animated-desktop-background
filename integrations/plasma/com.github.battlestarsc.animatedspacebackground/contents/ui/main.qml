// Plasma 6 wallpaper plugin: desktop and lock screen (kscreenlocker loads
// wallpaper plugins too). All drawing lives in AsciiView.qml.
import QtQuick
import QtQuick.Window
import org.kde.plasma.plasmoid

WallpaperItem {
    id: root

    AsciiView {
        anchors.fill: parent
        pixelRatio: Screen.devicePixelRatio
    }
}
