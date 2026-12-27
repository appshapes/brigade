# Brigade's logo

A B of five points and the edges that join them. No edge touches a point.

![The logo: the mark with the name beside it](side-by-side/brigade-side-by-side-on-light-800.png)

## Which file

| For | File |
| --- | --- |
| a page, a slide, a document on a light ground | `side-by-side/` or `stacked/`, `on-light` |
| the same on a dark ground or on the blue | `on-dark` |
| one ink: a stamp, an engraving, a fax | `blue`, `black` or `white` |
| the mark alone, where the name is already said | `mark/` |
| an app's icon | `icon/`: rounded corners, or `square` where the place rounds them itself |
| a place that asks for a large picture and shows it small, such as a plugin's listing | `icon/brigade-icon-for-small-1024.png` |
| a browser's tab, a phone's home screen | `favicon/` |
| Slack | `slack/slack-app-icon-1024.png`, `slack/slack-emoji-128.png` |
| a shared link, a repository's preview, an avatar | `social/` |

Take the `.svg` wherever it is accepted, the `.pdf` for print, and a `.png` otherwise. The number in a picture's name is
its width in pixels. An `.svg` with a number is the drawing for a mark shown that small: see below.

## Space

![The logo with its room around it, drawn in amber](usage/space.svg)

Keep a quarter of the mark's height free on every side. Nothing else stands in it: no words, no edge of a page, no
other logo.

## Smallest size

| Form | On a screen |
| --- | --- |
| The mark, or the icon | 16 pixels |
| The mark with its name beside it | 40 pixels high |
| The mark with its name below it | 72 pixels high |

Below these the gaps close on an ordinary screen, and the gaps are the idea. At 16, 24 and 32 pixels the mark has a
drawing of its own: take the picture made for that size, never a large one made smaller. Smallest sizes on paper have
not been tried; ask for a proof.

As an `.svg`, take the one with `-32` from 32 to 64 pixels, and the one with `-16` below that. The pixels are the screen's
own: a mark 20 wide on a screen of twice the pixels has 40.

Slack, a plugin's listing and an avatar take one large picture and make it small themselves. Their files here have the
drawing for 32 pixels at any size, with larger points and wider gaps, and hold where those places show them.

The emoji is what the bot of a Brigade server's Slack gateway puts on a message that it has sent on, in a workspace that
has the picture as a custom emoji named `brigade`
([The bot's reaction](../docs/project-owner/server/gateways.md#the-bots-reaction)).

## Colours

| Colour | Hex | RGB | Where |
| --- | --- | --- | --- |
| Blue | `#13315c` | 19, 49, 92 | the edges and the name on a light ground; the ground of the icon |
| Amber | `#f2a33c` | 242, 163, 60 | the five points |
| White | `#ffffff` | 255, 255, 255 | the edges and the name on a dark ground |

The blue is the board's own. The amber is pale on white: where the mark is small on a light ground, use the icon, which
brings its blue with it. No colour for print (CMYK, Pantone) has been matched; ask the printer to match the hex values.

## What not to do

- Do not change a colour, or give the points and the edges any other pair.
- Do not close the gaps, thicken the edges, or put an outline, a shadow or a gradient on it.
- Do not stretch, turn or slant it.
- Do not set the blue form on a dark ground or the white one on a light ground.
- Do not lay it on a busy picture; use the icon there.
- Do not type the name in another typeface beside the mark, or move the two nearer or further apart.

## The name's typeface

The letters are [Outfit](https://github.com/Outfitio/Outfit-Fonts) at weight 600, copyright 2021 The Outfit Project
Authors, under the [SIL Open Font License 1.1](https://openfontlicense.org). They are outlines here, so no file of the
set needs the typeface or carries it.

## On a web page

```html
<link rel="icon" href="/favicon.ico" sizes="16x16 32x32 48x48">
<link rel="icon" href="/favicon.svg" type="image/svg+xml">
<link rel="apple-touch-icon" href="/apple-touch-icon.png">
<meta property="og:image" content="https://<your host>/share-card-1200x630.png">
```

A web app's manifest names `icon-192.png` and `icon-512.png`, and the two `icon-maskable` ones with
`"purpose": "maskable"`.

## What each place asks for

Read on 25 December 2026; look again before relying on one.

| Place | What it asks | Source |
| --- | --- | --- |
| Slack, the app's icon | Shown at 512 and at 36 pixels; do not round the corners. The page names no size to upload. | [Slack](https://docs.slack.dev/concepts/app-design) |
| Slack, an emoji | Square, clear ground, under 128 KB | [Slack](https://slack.com/help/articles/206870177-Add-custom-emoji-and-aliases-to-your-workspace) |
| Google's results | Square, larger than 48 by 48; SVG is not in its list | [Google](https://developers.google.com/search/docs/appearance/favicon-in-search) |
| Android's mask | All that matters in a circle of 40% of the width around the middle | [web.dev](https://web.dev/articles/maskable-icon) |
| A shared link | At least 1200 by 630, under 8 MB | [Meta](https://developers.facebook.com/docs/sharing/webmasters/images/) |
| A GitHub repository's preview | 1280 by 640, under 1 MB | [GitHub](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/customizing-your-repositorys-social-media-preview) |

The iPhone's 180 pixels and the avatar's size were not found on a page that could be read; they are the usual ones.

## Changing it

The seven drawings in `masters/` are the only ones made by hand. `make brand` writes every other file here from them,
and `make brand-check`, which `make test` also runs, fails on one that is not what they make. Never edit a made file.
