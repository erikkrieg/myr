vim.opt.number = true
vim.opt.termguicolors = true
vim.opt.laststatus = 2
vim.opt.statusline = 'NVIM-CONFIG-READY'
vim.cmd('highlight myrDeclaration guifg=#d0a0f0')
if vim.env.NVIM_TEST_MODE == 'custom-filetype' then
  vim.api.nvim_create_autocmd('BufRead', { pattern = '*.myr', callback = function()
    vim.bo.filetype = 'json5'
  end })
end
vim.api.nvim_create_autocmd('VimEnter', { once = true, callback = function()
  local groups = {}
  for row, line in ipairs(vim.api.nvim_buf_get_lines(0, 0, -1, false)) do
    for key, needle in pairs({declaration = '^pane ', key = '"title"', grid = '^  "table"', variant = 'rows < 18'}) do
      local column = line:find(needle)
      if column then
        if key == 'grid' then column = column + 2 end
        groups[key] = vim.fn.synIDattr(vim.fn.synID(row, column, 1), 'name')
      end
    end
  end
  vim.fn.writefile({vim.json.encode({filetype = vim.bo.filetype,
    syntax = vim.b.current_syntax, number = vim.wo.number, groups = groups,
    color = vim.api.nvim_get_hl(0, {name = 'myrDeclaration'}).fg,
    runtime = vim.env.TUI_LAYOUT_NVIM_RUNTIME,
    buffer = vim.api.nvim_buf_get_name(0)})}, vim.env.NVIM_TEST_SEEN)
end })
