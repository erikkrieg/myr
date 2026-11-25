local root = vim.env.TUI_LAYOUT_NVIM_RUNTIME
vim.opt.runtimepath:append(root)
vim.cmd('source ' .. vim.fn.fnameescape(root .. '/ftdetect/myr.vim'))
if vim.bo.filetype == '' then
  vim.bo.filetype = 'myr'
end
if vim.bo.filetype == 'myr' and not vim.b.current_syntax then
  vim.cmd('runtime! syntax/myr.vim')
end
