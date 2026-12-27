# The providers' marks and Google's letters

Nothing here is drawn by us, and none of it may be recoloured or redrawn (ADR 0077).

| File | From |
| --- | --- |
| `google-light.png`, `google-dark.png` | The mark in Google's published sign-in buttons (`signin-assets.zip`, developers.google.com/identity/branding-guidelines, read on 2026-12-25), cut out of the button at four times its size |
| `microsoft.svg` | `ms-symbollockup_mssymbol_19.svg` of learn.microsoft.com/entra/identity-platform/howto-add-branding-in-apps, read on 2026-12-25, as it is |
| `google-sans.woff2` | Google Sans 14.000 at weight 500 and optical size 18, with the letters of "Sign in with Google" alone |
| `google-sans-licence.txt` | The SIL Open Font License 1.1 that Google Sans is given under, which goes with it into `licences.txt` |

The letters were cut from `ofl/googlesans/GoogleSans[GRAD,opsz,wght].ttf` of github.com/google/fonts (SHA-256
`d0a87d835a944b8b40d0e82a5651bb59ab97b936a2aeed5946eb57e7b2a3a90a`) with fonttools 4.60.1. Other words on that button need another cut:

```
fonttools varLib.instancer GoogleSans.ttf wght=500 opsz=18 GRAD=0 -o 500.ttf
pyftsubset 500.ttf --text="Sign in with Google" --flavor=woff2 --layout-features=kern,liga --no-hinting \
  --desubroutinize --name-IDs=0,1,2,4,5,6,13,14 --output-file=google-sans.woff2
```

Microsoft's Segoe UI is not here: its licence lets a page name it and not serve it.
