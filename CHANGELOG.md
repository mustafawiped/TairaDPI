# Changelog

## 0.5.0 (alpha)

### New

- **Automatic tuning.** On the first click TairaDPI measures your network, tries seven methods from the lightest to the heaviest and saves the one that works. It takes 30 seconds at most. **Reconfigure** in Settings measures again on another network.
- **New interface.** A light prism shows the connection live. Without a graphics card you get a plain logo.
- **English and Turkish.** The interface, the tray menu and the installer are in both languages. The interface opens in Turkish on a Turkish Windows and in English on any other; switch in Settings > **Language**.
- English README, documentation and scripts.

### Updating from 0.4.0

Run the new installer and keep the selected choice, **Install over it and keep the settings**. Uninstalling first resets your settings.

### Known limits

- The files are not code signed; SmartScreen and Microsoft Defender may warn you.
- The automatic method measures with Discord and Roblox. Where other sites are blocked but these are not, it may find nothing to fix; try the **Manual** method there.
- Tuning does not notice a network change by itself and measures over IPv4 only.
- QUIC/HTTP3, plain HTTP/80 and TCP/53 traffic is not processed.
- Windows sessions signed in with Microsoft Entra ID are not supported.

## 0.4.0 (alpha)

DNS protection over DoH, the compact 360 × 600 interface and the first one-file installer. See the [release page](https://github.com/mustafawiped/TairaDPI/releases/tag/v0.4.0) (in Turkish).
