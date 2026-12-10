// The parent supplies an entry transformed by official Volar; no Node executable is involved.
if (!process.versions.bun || !process.env.RS5250_VUE_TSC_PATH) throw new Error('Use ui/typecheck.ts');
require('vue-tsc').run(process.env.RS5250_VUE_TSC_PATH);
