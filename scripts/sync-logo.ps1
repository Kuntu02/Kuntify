$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @"
using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

public static class LogoMake {
  public static string Run(string srcPath, string iconPath, string icoPath) {
    using (var src = new Bitmap(srcPath)) {
      Rectangle circle = OpaqueBounds(src);
      using (var full = Scale(src, 512)) {
        full.Save(iconPath, ImageFormat.Png);
      }

      int[] sizes = { 16, 24, 32, 48, 64, 128, 256 };
      var pngs = new byte[sizes.Length][];
      for (int n = 0; n < sizes.Length; n++) {
        int size = sizes[n];
        using (var bmp = Scale(src, size))
        using (var ms = new System.IO.MemoryStream()) {
          bmp.Save(ms, ImageFormat.Png);
          pngs[n] = ms.ToArray();
        }
      }
      WriteIco(icoPath, sizes, pngs);
      return string.Format("circle {0},{1} {2}x{3}", circle.X, circle.Y, circle.Width, circle.Height);
    }
  }

  static Rectangle OpaqueBounds(Bitmap src) {
    int minX = src.Width, minY = src.Height, maxX = 0, maxY = 0;
    for (int y = 0; y < src.Height; y++) {
      for (int x = 0; x < src.Width; x++) {
        if (src.GetPixel(x, y).A < 16) continue;
        if (x < minX) minX = x;
        if (y < minY) minY = y;
        if (x > maxX) maxX = x;
        if (y > maxY) maxY = y;
      }
    }
    if (maxX <= minX) throw new Exception("logo has no opaque pixels");
    return new Rectangle(minX, minY, maxX - minX + 1, maxY - minY + 1);
  }

  static Bitmap Scale(Bitmap src, int size) {
    int work = size <= 48 ? size * 8 : size * 2;
    var big = new Bitmap(work, work, PixelFormat.Format32bppArgb);
    using (var g = Graphics.FromImage(big)) {
      g.Clear(Color.Transparent);
      g.InterpolationMode = InterpolationMode.HighQualityBicubic;
      g.SmoothingMode = SmoothingMode.AntiAlias;
      g.PixelOffsetMode = PixelOffsetMode.HighQuality;
      g.CompositingQuality = CompositingQuality.HighQuality;
      g.DrawImage(src, new Rectangle(0, 0, work, work), new Rectangle(0, 0, src.Width, src.Height), GraphicsUnit.Pixel);
    }
    Bitmap bmp = big;
    if (work != size) {
      bmp = new Bitmap(size, size, PixelFormat.Format32bppArgb);
      using (var g = Graphics.FromImage(bmp)) {
        g.Clear(Color.Transparent);
        g.InterpolationMode = InterpolationMode.HighQualityBicubic;
        g.PixelOffsetMode = PixelOffsetMode.HighQuality;
        g.DrawImage(big, new Rectangle(0, 0, size, size));
      }
      big.Dispose();
    }
    ClearOutside(bmp);
    // At tray and title-bar sizes the downscale turns the K and arcs into mud.
    // Snap interior pixels back to ink or green so both stay readable.
    if (size <= 24) ClarifySmall(bmp);
    return bmp;
  }

  static void ClarifySmall(Bitmap bmp) {
    int size = bmp.Width;
    var data = bmp.LockBits(new Rectangle(0, 0, size, size), ImageLockMode.ReadWrite, PixelFormat.Format32bppArgb);
    int stride = data.Stride;
    byte[] px = new byte[stride * size];
    Marshal.Copy(data.Scan0, px, 0, px.Length);
    for (int y = 0; y < size; y++) {
      for (int x = 0; x < size; x++) {
        int i = y * stride + x * 4;
        if (px[i + 3] < 40) {
          px[i] = 0; px[i + 1] = 0; px[i + 2] = 0; px[i + 3] = 0;
          continue;
        }
        int lum = (px[i + 2] * 3 + px[i + 1] * 6 + px[i]) / 10;
        if (lum < 90) {
          px[i] = 8; px[i + 1] = 8; px[i + 2] = 8;
        } else {
          px[i] = 34; px[i + 1] = 210; px[i + 2] = 92;
        }
      }
    }
    Marshal.Copy(px, 0, data.Scan0, px.Length);
    bmp.UnlockBits(data);
  }

  static void ClearOutside(Bitmap bmp) {
    int size = bmp.Width;
    var data = bmp.LockBits(new Rectangle(0, 0, size, size), ImageLockMode.ReadWrite, PixelFormat.Format32bppArgb);
    int stride = data.Stride;
    byte[] px = new byte[stride * size];
    Marshal.Copy(data.Scan0, px, 0, px.Length);
    float cx = (size - 1) * 0.5f;
    float cy = (size - 1) * 0.5f;
    float radius = size * 0.5f - 0.35f;
    for (int y = 0; y < size; y++) {
      for (int x = 0; x < size; x++) {
        float dx = x - cx;
        float dy = y - cy;
        float dist = (float)Math.Sqrt(dx * dx + dy * dy);
        float cover = Math.Max(0f, Math.Min(1f, radius + 0.65f - dist));
        int i = y * stride + x * 4;
        int a = (int)Math.Round(px[i + 3] * cover);
        px[i + 3] = (byte)a;
        if (a == 0) { px[i] = 0; px[i + 1] = 0; px[i + 2] = 0; }
      }
    }
    Marshal.Copy(px, 0, data.Scan0, px.Length);
    bmp.UnlockBits(data);
  }

  static void WriteIco(string path, int[] sizes, byte[][] pngs) {
    using (var fs = System.IO.File.Create(path))
    using (var bw = new System.IO.BinaryWriter(fs)) {
      bw.Write((ushort)0);
      bw.Write((ushort)1);
      bw.Write((ushort)sizes.Length);
      int offset = 6 + 16 * sizes.Length;
      for (int i = 0; i < sizes.Length; i++) {
        int size = sizes[i];
        bw.Write((byte)(size >= 256 ? 0 : size));
        bw.Write((byte)(size >= 256 ? 0 : size));
        bw.Write((byte)0);
        bw.Write((byte)0);
        bw.Write((ushort)1);
        bw.Write((ushort)32);
        bw.Write(pngs[i].Length);
        bw.Write(offset);
        offset += pngs[i].Length;
      }
      foreach (var png in pngs) bw.Write(png);
    }
  }
}
"@

$root = Split-Path $PSScriptRoot
$src = Join-Path $root 'assets\kuntify_logo.png'
if (-not (Test-Path $src)) { throw "missing $src" }
$icon = Join-Path $root 'assets\kuntify_icon.png'
$ico = Join-Path $root 'assets\kuntify.ico'
$msg = [LogoMake]::Run($src, $icon, $ico)
Copy-Item $icon (Join-Path $root 'assets\kuntify_logo_512.png') -Force
Write-Output $msg
Write-Output 'synced assets/kuntify_logo.png -> kuntify_icon.png, kuntify.ico and kuntify_logo_512.png'
