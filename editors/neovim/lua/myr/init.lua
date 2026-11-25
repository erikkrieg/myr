local M = {}
function M.setup(options)
  if vim.fn.has('nvim-0.11') == 0 then
    vim.notify('Myr LSP requires Neovim 0.11+. Syntax remains available; see :help myr.', vim.log.levels.WARN)
    return false
  end
  vim.lsp.config('myr', options or {})
  local command = vim.lsp.config.myr.cmd
  if type(command) == 'table' and vim.fn.executable(command[1]) ~= 1 then
    vim.notify('Myr server not found. Run :checkhealth myr for installation advice.', vim.log.levels.WARN)
    return false
  end
  vim.lsp.enable('myr')
  return true
end
return M
