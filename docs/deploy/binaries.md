# Binaries

Each [release](https://github.com/ndnci/mailcove/releases) contains:

| Archive | Platform |
| --- | --- |
| `mailcove-vX.Y.Z-linux-amd64.tar.gz` / `-arm64` | Linux, static (musl), runs on any distribution |
| `mailcove-vX.Y.Z-linux-amd64-headless.tar.gz` / `-arm64-headless` | Linux without the UI |
| `mailcove-vX.Y.Z-macos-arm64.tar.gz` / `-amd64` | macOS |
| `mailcove-vX.Y.Z-windows-amd64.zip` | Windows |

plus `SHA256SUMS`. Verify with `sha256sum -c SHA256SUMS --ignore-missing`.

## systemd

```ini
# /etc/systemd/system/mailcove.service
[Unit]
Description=Mailcove SMTP capture server
After=network.target

[Service]
ExecStart=/usr/local/bin/mailcove serve --config /etc/mailcove/mailcove.toml
DynamicUser=yes
StateDirectory=mailcove
Environment=MAILCOVE_DATABASE=/var/lib/mailcove/mailcove.db
Restart=on-failure
NoNewPrivileges=yes
ProtectSystem=strict
ProtectHome=yes
PrivateTmp=yes

[Install]
WantedBy=multi-user.target
```

```sh
sudo systemctl enable --now mailcove
```
