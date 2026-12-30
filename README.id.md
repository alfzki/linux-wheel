# Linux Wheel

[English](README.md) | **Bahasa Indonesia**

Aplikasi desktop ringan untuk Linux yang meniru fitur **Windows 11 Wheel / Microsoft Surface Dial** — dirancang untuk **GNOME Wayland** dan knob keyboard seperti **Dareu Flex 75** (`Fn + Knob`), serta perangkat *rotary dial* Linux lainnya yang mengirim event `BTN_0` dan `REL_DIAL`.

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
  Atur, tukar urutan, atau ganti **keenam slot** dengan tool bawaan (**Volume**, **Scroll**, **Zoom**, **Undo**, **Brightness**) maupun beberapa tool **Custom** sekaligus — lengkap dengan kustomisasi **nama tool** (otomatis menyesuaikan ukuran & terbungkus rapi agar tidak pernah *overflow* keluar lingkaran tengah) serta **4 jenis kustomisasi ikon** (24 ikon vektor bawaan, emoji/teks singkat, ikon simbolik sistem Adwaita, atau file SVG/PNG kustom).
- **Aplikasi Pengaturan Visual (`linux-wheel-settings`):**
  Tampilan pengaturan GTK4 / Libadwaita bawaan dengan pratinjau roda interaktif secara langsung, dropdown pemilihan untuk 6 slot tool, perekam shortcut keyboard, pemilih ikon visual, pengelola profil per-aplikasi 6 tool, dan simpan otomatis secara instan.
- **Profil Khusus per Aplikasi untuk Semua 6 Tool (`[[app_profiles]]`):**
  Otomatis mengganti **keenam slot roda** (atau hanya slot tertentu) berdasarkan nama aplikasi (`WM_CLASS`) maupun judul tab browser (misal **Figma** di Firefox/Chrome), serta mengingat tool terakhir yang dipakai di masing-masing aplikasi.
- **Zoom Halus 125 Hz Ala Cubit Touchpad di Wayland:**
  Pilih metode zoom sesuai selera: cubit 2 jari touchpad (`method = "pinch"`), `Ctrl + Scroll` (`"scroll"`), atau `Ctrl + +/-` (`"keys"`), plus klik untuk reset zoom (`Ctrl + 0`).
- **Overlay Native GNOME Wayland (GNOME Shell 45–51):**
  - Digambar langsung di dalam GNOME Shell memakai Cairo — **tidak mencuri fokus aplikasi**, selalu di atas (termasuk aplikasi *fullscreen*), muncul di dekat kursor, dan otomatis mendeteksi aplikasi yang sedang aktif untuk profil per-app.
- **Daemon Ringan Tanpa Dependensi Sistem Tambahan:**
  - Backend murni Rust (`evdev` + `/dev/uinput`), RAM ~1,6 MB, deteksi perangkat otomatis & *auto-reconnect* saat dongle dicabut/sleep, menyimpan tool aktif terakhir, serta **auto-reload `config.toml`** tanpa perlu restart service.

---

## Arsitektur

```text
Knob Fisik (mis. Dareu Flex 75: 260d:0042)
        │  evdev (/dev/input/event*, BTN_0 + REL_DIAL)
        ▼
┌──────────────────────────────────────────┐
│  linux-wheel-daemon (Rust, user-space)   │
│  • Deteksi otomatis & auto-reconnect     │
│  • State machine (hybrid / click / hold) │
│  • Auto-reload ~/.config/linux-wheel/    │
└───────┬──────────────────────────┬───────┘
        │ /dev/uinput              │ Unix Socket JSON
        │ (keyboard & mouse virtual)│ ($XDG_RUNTIME_DIR/linux-wheel.sock)
        ▼                          ▼
 Aplikasi Wayland & OSD GNOME  GNOME Shell Extension (UI Roda Cairo)
                               + Pratinjau cepat GTK4/GJS (opsional)
```

---

## Persyaratan

- **OS / Desktop:** Linux dengan **GNOME Shell 45–51** di Wayland (teruji di Fedora Workstation GNOME 51)
- **Tool kompilasi:** Rust (`cargo`, `rustc`) — tidak butuh paket sistem `-devel`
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
   ```bash
   chmod +x install.sh
   ./install.sh
   ```

2. **Aktifkan daemon di latar belakang:**
   ```bash
   systemctl --user enable --now linux-wheel.service
   ```

3. **Aktifkan GNOME Shell Extension native:**
   - Di GNOME Wayland, lakukan **log out & log in 1x** agar GNOME Shell mengenali ekstensi baru.
   - Setelah masuk kembali, jalankan:
     ```bash
     gnome-extensions enable linux-wheel@local
     ```

### Tes Visual Cepat (Tanpa Log Out)

Jika ingin langsung mencoba tampilan roda sebelum log out, jalankan pratinjau GTK4/GJS bawaan:

```bash
gjs -m ui-preview/wheel-preview.js
```

*(Hentikan dengan `Ctrl+C` setelah kamu mengaktifkan ekstensi native GNOME Shell.)*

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
- **Ikon simbolik sistem (Adwaita):** `"symbolic:media-playback-start-symbolic"`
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

### Profil Khusus per Aplikasi untuk Semua 6 Tool (memerlukan GNOME Shell Extension)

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
