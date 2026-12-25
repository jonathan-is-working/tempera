-- Loads a palette file and applies it to the editor.
local M = {}

local defaults = {
  contrast = 0.55,
  transparent = false,
  styles = { comments = "italic", keywords = "none" },
}

---@param path string
---@return table<string, string>
local function read_palette(path)
  local colors = {}
  for line in io.lines(path) do
    local name, hex = line:match("^(%w+)%s*=%s*(#%x+)$")
    if name and hex then
      colors[name] = hex:lower()
    end
  end
  return colors
end

function M.setup(options)
  M.options = vim.tbl_deep_extend("force", defaults, options or {})
  local colors = read_palette(vim.fn.stdpath("config") .. "/palette.txt")

  vim.api.nvim_set_hl(0, "Normal", { fg = colors.ink, bg = colors.canvas })
  vim.keymap.set("n", "<leader>tp", function()
    print(("%d colors loaded"):format(vim.tbl_count(colors)))
  end)
end

return M
