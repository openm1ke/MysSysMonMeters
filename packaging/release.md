## MySysMon Meters · Windows 10 / 11

CPU, RAM, dedicated VRAM and network speeds in the taskbar. Choose gauges, pie charts, history graphs or text, customize the layout and switch between English and Russian.

| Windows | Download |
| --- | --- |
| Intel / AMD 64-bit · Windows 10 or 11 | **x64** |
| Intel / AMD 32-bit · Windows 10 | **x86** |
| Windows on Arm · Windows 10 or 11 | **arm64** |

**Portable.zip** — extract the entire folder to a writable location. Keep portable.flag next to rust_taskbar_monitor.exe. Settings and logs stay in the data folder.

**Setup.exe** — per-user installation with a Start menu shortcut and uninstaller. Exit any running instance from the tray first. Double-click the tray gauge to open settings.

Windows 10 version 1809 or later. The ARM64 package installs a native ARM64 application. The setup wizard uses x86 emulation on Arm. Runtime tested on Windows 10 x64. Windows 11 taskbar placement and physical ARM64 devices remain unverified. Files are unsigned. SHA256SUMS.txt lists the checksums.

---

## Установка

Выберите **x64** для обычных 64-разрядных ПК Intel и AMD, **x86** для 32-разрядной Windows 10 или **arm64** для Windows на Arm. Поддерживаемая цель — Windows 10 версии 1809 и новее, включая Windows 11.

- **Portable.zip** — распакуйте весь архив в папку с правом записи. Сохраните portable.flag рядом с EXE. Настройки и журнал будут в папке data.
- **Setup.exe** — установщик для текущего пользователя с ярлыком в меню «Пуск» и удалением через Windows. Перед обновлением закройте приложение через трей.

Двойной щелчок по значку в трее открывает настройки. На Arm мастер установки работает через эмуляцию x86, само приложение собрано под ARM64. Работа проверена на Windows 10 x64. Положение панели на Windows 11 и работа на физическом ARM64-устройстве пока не проверены. Цифровой подписи нет. Контрольные суммы приведены в SHA256SUMS.txt.
