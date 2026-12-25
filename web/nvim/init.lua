-- Editor settings for the tempera preview. The colorscheme itself is the exported file.
vim.g.mapleader = " "

local o = vim.o
o.number = true
o.relativenumber = true
o.cursorline = true
o.signcolumn = "yes"
o.termguicolors = true
o.showmode = false
o.laststatus = 3
o.showtabline = 2
o.scrolloff = 4
o.wrap = false
o.mouse = "a"
o.mousemodel = "extend"
o.ignorecase = true
o.smartcase = true
o.splitright = true
o.splitbelow = true
o.hidden = true
o.expandtab = true
o.shiftwidth = 4
o.timeoutlen = 500
o.path = "**"
o.wildoptions = "pum"
o.completeopt = "menuone,noselect,popup"
vim.opt.shortmess:append("Ic")
pcall(function()
  o.autocomplete = true
end)

vim.g.netrw_banner = 0
vim.g.netrw_liststyle = 3
vim.g.netrw_winsize = 22
pcall(vim.cmd.packadd, "netrw")

dofile(vim.env.TEMPERA_THEME)

-- Status line and buffer line ------------------------------------------------
local modes = {
  n = "NORMAL",
  i = "INSERT",
  v = "VISUAL",
  V = "V-LINE",
  ["\22"] = "V-BLOCK",
  c = "COMMAND",
  R = "REPLACE",
  s = "SELECT",
  t = "TERMINAL",
}

function _G.TemperaStatus()
  local mode = modes[vim.fn.mode()] or "NORMAL"
  local counts = vim.diagnostic.count(0)
  local signs = { { "Error", "E" }, { "Warn", "W" }, { "Info", "I" }, { "Hint", "H" } }
  local diagnostics = ""
  for severity, sign in ipairs(signs) do
    if (counts[severity] or 0) > 0 then
      diagnostics = diagnostics .. ("%%#Diagnostic%s#%s%d "):format(sign[1], sign[2], counts[severity])
    end
  end
  return table.concat({
    "%#CurSearch# " .. mode .. " %#StatusLine# %f %m ",
    diagnostics,
    "%#StatusLine#%=%{&filetype}  %l:%c  %P ",
  })
end

function _G.TemperaBuffers()
  local current = vim.api.nvim_get_current_buf()
  local parts = {}
  for _, buf in ipairs(vim.api.nvim_list_bufs()) do
    if vim.bo[buf].buflisted and vim.api.nvim_buf_get_name(buf) ~= "" then
      local name = vim.fs.basename(vim.api.nvim_buf_get_name(buf))
      parts[#parts + 1] = ("%%%d@v:lua.TemperaOpenBuffer@%%#%s# %s%s %%X"):format(
        buf,
        buf == current and "TabLineSel" or "TabLine",
        name,
        vim.bo[buf].modified and " +" or ""
      )
    end
  end
  return table.concat(parts) .. "%#TabLineFill#"
end

function _G.TemperaOpenBuffer(buf)
  vim.api.nvim_set_current_buf(buf)
end

o.statusline = "%!v:lua.TemperaStatus()"
o.tabline = "%!v:lua.TemperaBuffers()"

-- Mappings -------------------------------------------------------------------
local map = vim.keymap.set
map("n", "<leader>e", "<cmd>Lexplore<cr>", { desc = "File explorer" })
map("n", "<leader>f", ":find ", { desc = "Find file" })
map("n", "<leader>d", vim.diagnostic.open_float, { desc = "Line diagnostics" })
-- Browsers keep Ctrl+W for themselves.
map("n", "<leader>w", "<C-w>", { desc = "Window commands" })
map("n", "<S-l>", "<cmd>bnext<cr>", { desc = "Next buffer" })
map("n", "<S-h>", "<cmd>bprevious<cr>", { desc = "Previous buffer" })
map("n", "<Esc>", "<cmd>nohlsearch<cr><Esc>")
map("i", "<Tab>", function()
  return vim.fn.pumvisible() == 1 and "<C-n>" or "<Tab>"
end, { expr = true })
map("i", "<S-Tab>", function()
  return vim.fn.pumvisible() == 1 and "<C-p>" or "<S-Tab>"
end, { expr = true })

vim.api.nvim_create_autocmd("TextYankPost", {
  callback = function()
    vim.hl.on_yank({ timeout = 150 })
  end,
})

-- Leave nothing behind, even when tempera is stopped with Ctrl+C.
vim.api.nvim_create_autocmd("VimLeave", {
  callback = function()
    vim.fn.delete(vim.fs.dirname(vim.env.TEMPERA_THEME), "rf")
  end,
})

vim.api.nvim_create_autocmd("FileType", {
  callback = function(args)
    pcall(vim.treesitter.start, args.buf)
  end,
})

-- Sample diagnostics, git signs and hover text for palette.rs -----------------
vim.diagnostic.config({ virtual_text = true, severity_sort = true })
local ns = vim.api.nvim_create_namespace("tempera")

local function find_line(lines, text)
  for i, line in ipairs(lines) do
    local col = line:find(text, 1, true)
    if col then
      return i - 1, col - 1
    end
  end
end

local docs = {
  solve_contrast = {
    "```rust",
    "fn solve_contrast(&self, canvas: Rgb, target: f64) -> Oklch",
    "```",
    "Finds the lightness that reaches `target` contrast on `canvas`.",
  },
  glaze = {
    "```rust",
    "pub fn glaze(&self, canvas: Rgb, vivid: bool) -> Result<Rgb>",
    "```",
    "Returns this pigment as it will appear on `canvas`.",
  },
}

vim.api.nvim_create_autocmd("BufReadPost", {
  pattern = "*/palette.rs",
  callback = function(args)
    local buf = args.buf
    local lines = vim.api.nvim_buf_get_lines(buf, 0, -1, false)
    local items = {}
    local function report(text, message, severity)
      local row, col = find_line(lines, text)
      if row then
        items[#items + 1] = {
          lnum = row,
          col = col,
          end_col = col + #text,
          message = message,
          severity = severity,
          source = "rustc",
        }
      end
    end
    report("label", "unused variable: `label`", vim.diagnostic.severity.WARN)
    report("missing_glaze", "cannot find value `missing_glaze` in this scope", vim.diagnostic.severity.ERROR)
    vim.diagnostic.set(ns, buf, items)

    for text, sign in pairs({ ["pub chroma"] = "Add", ["pub hue"] = "Add", ["pub fn glaze"] = "Change" }) do
      local row = find_line(lines, text)
      if row then
        vim.api.nvim_buf_set_extmark(buf, ns, row, 0, {
          sign_text = "▎",
          sign_hl_group = "GitSigns" .. sign,
          priority = 1,
        })
      end
    end

    map("n", "K", function()
      local text = docs[vim.fn.expand("<cword>")]
      if text then
        vim.lsp.util.open_floating_preview(text, "markdown", { border = "rounded" })
      else
        vim.notify("No information available")
      end
    end, { buffer = buf, desc = "Hover" })
  end,
})
