# tempera

Paint your own Neovim colorscheme, then take it home.

## Pick a mood

Start from a **palette**, or from *any picture* you like. Every color
keeps enough contrast, so the code stays `readable`.

- Roll until something feels right
  - Lock the colors you love
  - The others keep changing
- Click a word to edit its color

### Mix by hand

```python
ochre = Pigment("ochre", hue=78.0)
for pigment in mix(ochre, count=3):
    print(pigment.name)
```

## What it covers

| Part       | Groups | Ready |
|------------|--------|-------|
| Editor     | 60     | yes   |
| Treesitter | 70     | yes   |
| Terminal   | 16     | yes   |

#### Before you share it

- [x] Check the light mode
- [-] Try it on a real project
- [ ] Send the link to a friend

> A theme is done when you stop noticing it.

---

Read more in the [Neovim manual](https://neovim.io/doc/user/syntax.html).
