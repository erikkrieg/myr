if vim.b.did_ftplugin then return end
vim.b.did_ftplugin = true
local undo = {}
for name, value in pairs({ shiftwidth = 2, softtabstop = 2, expandtab = true, commentstring = '// %s' }) do
  if not vim.api.nvim_get_option_info2(name, { buf = 0 }).was_set then
    vim.bo[name] = value
    table.insert(undo, 'setlocal ' .. name .. '<')
  end
end
table.insert(undo, 'unlet! b:did_ftplugin')
vim.b.undo_ftplugin = table.concat(undo, ' | ')
