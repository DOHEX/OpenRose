# README banner

`banner.html` is the source of `banner-dark.png` and `banner-light.png`, the 1280×640 header of the repository README (also the size GitHub uses for a social preview). Its colors are a snapshot of the site palette. When refreshing the banner, copy the brand and status colors from `app/theme.json` and the remaining colors from `site/src/styles/global.css`. Render it on macOS for SF Pro and PingFang:

```sh
for theme in dark light; do
  "/Applications/Helium.app/Contents/MacOS/Helium" --headless=new --hide-scrollbars \
    --force-device-scale-factor=2 --window-size=1280,640 --virtual-time-budget=1500 \
    --screenshot="$PWD/design/readme/banner-$theme.png" \
    "file://$PWD/design/readme/banner.html?theme=$theme"
done
```

Any Chromium-based browser works in place of Helium.
