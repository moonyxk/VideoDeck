# Linux-Paketierung

## Stream Deck

`70-streamdeck.rules` nach `/usr/lib/udev/rules.d/` kopieren und udev neu laden:

```bash
sudo udevadm control --reload-rules
sudo udevadm trigger
```

## Virtuelle Kamera

`v4l2loopback` ist bewusst keine gebündelte Abhängigkeit. Beispiel:

```bash
sudo modprobe v4l2loopback devices=1 video_nr=10 card_label=VideoDeck exclusive_caps=1
```

VideoDeck schreibt über FFmpeg YUYV auf `/dev/video10`. Secure Boot kann ein signiertes Modul/DKMS-Setup erfordern.
