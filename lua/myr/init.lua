local M = {}
function M.setup(options)
  vim.lsp.config('myr', options or {})
  vim.lsp.enable('myr')
end
return M
