# Linux Wheel

[English](README.md) | **Bahasa Indonesia**

Aplikasi desktop ringan dan universal untuk Linux yang meniru fitur **Windows 11 Wheel / Microsoft Surface Dial** — mendukung **GNOME Wayland**, **KDE Plasma**, **Hyprland**, **Sway**, dan desktop/WM Linux lainnya, dirancang untuk knob keyboard seperti **Dareu Flex 75** (`Fn + Knob`), serta perangkat *rotary dial* Linux lainnya yang mengirim event `BTN_0` dan `REL_DIAL`.

| Tampilan Roda Melingkar | Demo Penggunaan (GNOME Wayland) |
| :---: | :---: |
| ![Tampilan Linux Wheel](assets/screenshot.png) | ![Demo penggunaan Linux Wheel](assets/demo.gif) |

*Berpindah tool pada roda melingkar dan mengatur Brightness serta Volume dengan OSD bawaan GNOME.*

---

## Fitur Utama

- **Dua Mode Operasi (bisa diganti kapan saja di `config.toml`):**
  - **Mode 1 (`hybrid`, bawaan — gaya Surface Dial Windows 11):**
    - Tahan knob → putar → lepas untuk langsung memilih tool dan menutup roda.
    - Tahan knob → lepas *tanpa diputar* agar roda tetap terbuka, putar bebas ke tool yang diinginkan, lalu klik sekali untuk konfirmasi.
    - Klik singkat saat roda tertutup menjalankan aksi klik tool aktif (misal: Mute di Volume, Reset Zoom `Ctrl+0` di Zoom, Undo di Undo, Play/Pause di Custom).
  - **Mode 2 (`click` — Sekali Tekan Buka / Sekali Tekan Pilih):**
    - Tekan knob sekali untuk langsung membuka roda (tanpa perlu ditahan) → putar untuk memilih menu → tekan knob sekali lagi untuk konfirmasi & menutup roda.
- **Kustomisasi Penuh ke-6 Slot Tool (Gaya Windows 11 Wheel):**
  Atur, tukar urutan, atau ganti **keenam slot** dengan tool bawaan (**Volume**, **Scroll**, **Zoom**, **Undo**, **Brightness**) maupun beberapa tool **Custom** sekaligus — lengkap dengan kustomisasi **nama tool** (otomatis menyesuaikan ukuran & terbungkus rapi agar tidak pernah *overflow* keluar lingkaran tengah) serta **4 jenis kustomisasi ikon** (24 ikon vektor bawaan, emoji/teks singkat, ikon simbolik sistem multi-tema Adwaita/Breeze/Papirus/hicolor, atau file SVG/PNG kustom).
- **Aplikasi Pengaturan Visual (`linux-wheel-settings`):**
  Tampilan pengaturan GTK4 / Libadwaita bawaan dengan pratinjau roda interaktif secara langsung, dropdown pemilihan untuk 6 slot tool, perekam shortcut keyboard, pemilih ikon visual, pengelola profil per-aplikasi 6 tool, dan simpan otomatis secara instan.
- **Profil Khusus per Aplikasi untuk Semua 6 Tool (`[[app_profiles]]`):**
  Otomatis mengganti **keenam slot roda** (atau hanya slot tertentu) berdasarkan nama aplikasi (`WM_CLASS`) maupun judul tab browser (misal **Figma** di Firefox/Chrome), serta mengingat tool terakhir yang dipakai di masing-masing aplikasi — mendukung **GNOME**, **KDE Plasma 5 & 6**, **Hyprland**, **Sway / i3**, dan **X11**.
- **Zoom Halus 125 Hz & Kontrol Universal:**
  Pilih metode zoom sesuai selera: cubit 2 jari touchpad (`method = "pinch"`), `Ctrl + Scroll` (`"scroll"`), atau `Ctrl + +/-` (`"keys"`), plus opsi universal `wpctl` (Volume PipeWire) dan `brightnessctl` (kecerahan layar) untuk WM minimalis.
- **Overlay Native untuk Berbagai Desktop (Tanpa Mencuri Fokus & Muncul di Atas Fullscreen):**
  - **GNOME Wayland (GNOME Shell 45–51):** Ekstensi native GNOME Shell berbasis Cairo — muncul di dekat kursor, selalu di atas, tanpa mencuri fokus.
  - **KDE Plasma, Hyprland, Sway, Niri, Wayfire, Cosmic:** Program overlay **Rust murni** berbasis Wayland Layer Shell (`linux-wheel-overlay`, ~3,6 MB, tanpa dependensi GTK/GJS/Electron) — tembus klik, selalu di atas fullscreen, tanpa mencuri fokus, plus opsi `--follow-cursor` khusus Hyprland.
- **Daemon Rust Murni Tanpa Dependensi Paket `-devel`:**
  - Backend murni Rust (`evdev` + `/dev/uinput` + pendeteksi jendela Hyprland/Sway/X11 + jembatan D-Bus untuk KDE), deteksi perangkat otomatis & *auto-reconnect*, **auto-reload `config.toml`**, serta mode simulasi `--sim` untuk mengetes tanpa knob fisik.

---

## Dukungan Desktop & Window Manager

| Desktop / WM | Daemon (`evdev`/`uinput`) | Tampilan Roda (Overlay) | Deteksi Aplikasi Aktif (`app_profiles`) |
| :--- | :---: | :--- | :--- |
| **GNOME (Wayland 45–51)** | ✅ | Ekstensi GNOME Shell | Ekstensi GNOME Shell (Unix socket) |
| **KDE Plasma 5 & 6 (Wayland)** | ✅ | `linux-wheel-overlay` (`wlr-layer-shell`) | Skrip KDE KWin → D-Bus sesi |
| **Hyprland** | ✅ | `linux-wheel-overlay` (`wlr-layer-shell` + `--follow-cursor`) | Bawaan daemon (`.socket2.sock`) |
| **Sway / i3** | ✅ | `linux-wheel-overlay` (`wlr-layer-shell`) | Bawaan daemon (`SWAYSOCK` / `I3SOCK`) |
| **Niri / Wayfire / Cosmic / wlroots** | ✅ | `linux-wheel-overlay` (`wlr-layer-shell`) | D-Bus sesi (`dev.linuxwheel.Daemon`) |
| **XFCE / Cinnamon / MATE (X11)** | ✅ | `ui-preview/wheel-preview.js` (GTK4) | Bawaan daemon (`x11rb`) |

---

## Arsitektur

```text
Knob Fisik (mis. Dareu Flex 75: 260d:0042)
        │  evdev (/dev/input/event*, BTN_0 + REL_DIAL)
        ▼
┌────────────────────────────────────────────────────────┐
│  linux-wheel-daemon (Rust murni, user-space)           │
│  • Deteksi otomatis & auto-reconnect                   │
│  • State machine (hybrid / click / hold / toggle)      │
│  • Pendeteksi jendela Hyprland / Sway / X11 bawaan     │
│  • Jembatan D-Bus sesi (dev.linuxwheel.Daemon / KDE)   │
│  • Auto-reload ~/.config/linux-wheel/config.toml       │
└───────┬───────────────────────────────────────┬────────┘
        │ /dev/uinput (+ wpctl / brightnessctl) │ Unix Socket JSON
        │ (keyboard, mouse & touchpad virtual)  │ ($XDG_RUNTIME_DIR/linux-wheel.sock)
        ▼                                       ▼
  Aplikasi Linux & OSD Desktop     ┌────────────────────────────────────┐
                                   │ GNOME: Ekstensi GNOME Shell        │
                                   │ KDE / Hyprland / Sway / wlroots:   │
                                   │   linux-wheel-overlay (Rust murni  │
                                   │   wlr-layer-shell, tanpa GTK/GJS)  │
                                   └────────────────────────────────────┘
```

---

## Persyaratan

- **OS / Desktop:** Linux Wayland atau X11 (**GNOME 45–51**, **KDE Plasma 5 & 6**, **Hyprland**, **Sway**, **Niri**, **XFCE**, dll.)
- **Tool kompilasi:** Rust (`cargo`, `rustc`) — **tidak butuh paket sistem `-devel`**
- **Paket opsional saat dijalankan:**
  - `gjs`, `gtk4`, `libadwaita` — hanya dibutuhkan jika ingin memakai aplikasi pengaturan visual `linux-wheel-settings` (daemon dan `linux-wheel-overlay` tidak membutuhkannya)
  - `wpctl` / `brightnessctl` — opsional di WM minimalis (Hyprland/Sway) jika tombol media/kecerahan belum di-bind
- **Izin perangkat:** User perlu akses baca/tulis ke `/dev/input/event*` dan `/dev/uinput` (umumnya cukup tergabung di grup `input`)

### Cek / Beri Izin Perangkat

Pastikan user kamu bisa mengakses `/dev/uinput` tanpa `sudo`:

```bash
groups                  # pastikan memuat 'input'
ls -l /dev/uinput       # harus bisa diakses user / grup 'input'
```

Jika distro Linux kamu belum memberi izin `/dev/uinput` untuk grup `input`:

```bash
sudo usermod -aG input "$USER"
sudo cp udev/99-linux-wheel.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules && sudo udevadm trigger
```

*(Log out lalu log in kembali setelah menambahkan user ke grup `input`.)*

---

## Cara Pasang

1. **Kompilasi & pasang ke folder user (`~/.local` & `~/.config`, tanpa `sudo`):**
   `install.sh` otomatis mendeteksi desktop kamu (GNOME, KDE Plasma, Hyprland, Sway, dll.) dan memasang integrasi yang sesuai:
   ```bash
   chmod +x install.sh
   ./install.sh
   ```

2. **Aktifkan layanan di latar belakang:**
   - **Di GNOME Wayland:**
     ```bash
     systemctl --user enable --now linux-wheel.service
     ```
     Lalu lakukan **log out & log in 1x** agar GNOME Shell mengenali ekstensi baru, dan jalankan:
     ```bash
     gnome-extensions enable linux-wheel@local
     ```
   - **Di KDE Plasma, Hyprland, Sway, Niri, Wayfire, dll. (Wayland Layer Shell):**
     ```bash
     systemctl --user enable --now linux-wheel.service linux-wheel-overlay.service
     ```
     *(Di KDE Plasma, `install.sh` otomatis memasang & mengaktifkan skrip KWin pendeteksi jendela aktif. Di Hyprland, kamu juga bisa menambahkan opsi `--follow-cursor` pada `linux-wheel-overlay` agar roda muncul mengikuti kursor.)*

### Tes Visual & Simulasi Tanpa Knob Fisik

Ingin mencoba overlay tanpa knob fisik (atau menguji renderer Rust murni langsung di GNOME)?

```bash
# Pratinjau overlay Rust murni di GNOME (atau simpan contoh gambar PNG 2x HiDPI):
linux-wheel-overlay --preview
linux-wheel-overlay --render-png /tmp/wheel.png --highlight 2

# Kirim sinyal simulasi knob & perpindahan aplikasi ke daemon yang berjalan:
linux-wheel-daemon --sim open
linux-wheel-daemon --sim next
linux-wheel-daemon --sim app:firefox:Figma
linux-wheel-daemon --sim close
```

---

## Pengaturan

### Cara 1: Aplikasi Pengaturan Visual (Disarankan)

Buka **Linux Wheel Settings** dari menu aplikasi GNOME atau jalankan di terminal:

```bash
linux-wheel-settings
```

Kamu bisa langsung mengatur keenam slot tool (seperti di Settings Windows 11), mengganti nama & ikon tool, merekam shortcut keyboard, membuat profil 6-tool per aplikasi (termasuk preset siap pakai untuk Figma, Firefox, dan VS Code), dan melihat hasilnya secara langsung di pratinjau roda.

### Cara 2: Edit `config.toml` Secara Manual

File konfigurasi user berada di:

```text
~/.config/linux-wheel/config.toml
```

Lihat [config/config.example.toml](config/config.example.toml) untuk daftar lengkap opsi beserta keterangannya. **Setiap perubahan yang disimpan otomatis terbaca dalam ~1 detik** saat idle tanpa perlu restart daemon.

### Kustomisasi Ikon (4 Pilihan Format)

Kolom `icon` pada setiap tool mendukung:
- **24 ikon vektor bawaan:** `"volume"`, `"scroll"`, `"zoom"`, `"undo"`, `"brightness"`, `"custom"`, `"tabs"`, `"layers"`, `"brush"`, `"media"`, `"skip"`, `"music"`, `"timeline"`, `"rotate"`, `"palette"`, `"sliders"`, `"crop"`, `"history"`, `"workspace"`, `"window"`, `"code"`, `"terminal"`, `"search"`, `"star"`
- **Emoji atau teks singkat:** `"text:🎨"`, `"text:Aa"`, `"text:±"`
- **Ikon simbolik sistem (Adwaita / Breeze / Papirus / hicolor):** `"symbolic:media-playback-start-symbolic"`
- **File SVG atau PNG sendiri:** `"file:figma.svg"` (warna asli) atau `"mono:lucide-pen.svg"` (diwarnai putih bersih agar terlihat jelas di roda gelap; otomatis mencari di `~/.config/linux-wheel/icons/`)

### Ganti Mode Operasi 1 ↔ Mode 2 & Atur Kecepatan Muncul Menu

```toml
[behavior]
# Lama tahan knob (ms) sebelum roda muncul di Mode 1 (0 = instan, 120-180 = cepat, 250-350 = santai)
hold_threshold_ms = 180

# "hybrid" = Mode 1 (tahan -> putar -> lepas, atau tahan -> lepas -> putar -> klik)
# "click"  = Mode 2 (tekan sekali buka -> putar -> tekan sekali lagi pilih & tutup)
# "hold"   = Khusus tahan -> putar -> lepas
# "toggle" = Tahan untuk buka -> lepas -> putar -> klik
menu_mode = "hybrid"
```

### Mengubah Fungsi Tool `Custom`

```toml
[[tools]]
id = "custom"
label = "Media"
icon = "custom"
kind = "custom"
step_threshold = 300
cw_keys = ["NEXTSONG"]
ccw_keys = ["PREVIOUSSONG"]
click_keys = ["PLAYPAUSE"]
```

### Profil Khusus per Aplikasi untuk Semua 6 Tool (GNOME, KDE Plasma, Hyprland, Sway & X11)

`app_match` mencocokkan **nama aplikasi (`WM_CLASS`) maupun judul tab/jendela aktif** — jadi web app seperti **Figma** di dalam tab Firefox/Chrome pun bisa terdeteksi otomatis saat kamu berpindah tab! Setiap profil bisa mengganti **keenam tool sekaligus** (`[[app_profiles.tools]]`) atau hanya slot tertentu (`[[app_profiles.slot_overrides]]`).

```toml
[[app_profiles]]
name = "Figma"
app_match = "figma"

[[app_profiles.tools]]
id = "figma-zoom"
label = "Canvas Zoom"
icon = "zoom"
kind = "zoom"
method = "pinch"
step_threshold = 100

[[app_profiles.tools]]
id = "figma-layers"
label = "Layer Order"
icon = "layers"
kind = "custom"
step_threshold = 200
cw_keys = ["RIGHTBRACE"]        # Bring Forward
ccw_keys = ["LEFTBRACE"]        # Send Backward
click_keys = ["LEFTSHIFT", "1"] # Zoom to Fit
# ...atau atur semua 6 slot dengan mudah lewat aplikasi `linux-wheel-settings`!
```

---

## Pemecahan Masalah

- **Lihat log daemon secara langsung:**
  ```bash
  journalctl --user -u linux-wheel.service -f
  ```
- **Cek sinyal mentah knob:**
  ```bash
  evtest
  ```
  Pilih perangkat `System Multi Axis` / dial dan pastikan muncul event `BTN_0` dan `REL_DIAL`.
- **Ekstensi belum muncul di `gnome-extensions list`:**
  Pastikan kamu sudah melakukan 1x log out & log in setelah menjalankan `./install.sh`.

---

## Cara Copot Pemasangan (Uninstall)

```bash
chmod +x uninstall.sh
./uninstall.sh
```

*(File konfigurasi pribadi `~/.config/linux-wheel/config.toml` tetap dipertahankan kecuali kamu menghapusnya sendiri.)*

---

## Referensi & Inspirasi

- [surface-dial-linux](https://github.com/daniel5151/surface-dial-linux) (`surface-dial-daemon`) — Inspirasi arsitektur daemon Rust `evdev` + `uinput` dan ergonomi mode Surface Dial.
- [Kando](https://github.com/kando-menu/kando) — Inspirasi konsep radial menu modern dan integrasi GNOME Shell Extension di Wayland.

## Lisensi

Dirilis di bawah [Lisensi MIT](LICENSE).
