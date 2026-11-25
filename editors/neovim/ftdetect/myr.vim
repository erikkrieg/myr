augroup myr_filetype
  autocmd!
  autocmd BufRead,BufNewFile *.myr if empty(&l:filetype) | setfiletype myr | endif
augroup END
