import js from '@eslint/js';
import reactHooks from 'eslint-plugin-react-hooks';
import globals from 'globals';
import tseslint from 'typescript-eslint';

const FUNCTION_LINES = { max: 40, skipBlankLines: true, skipComments: true };

// ui/DESIGN.md: five text sizes, the 4px spacing scale (4 8 12 16 24 32 40 64), 4px and 8px corners.
const SPACE = '(p|px|py|pt|pb|pl|pr|ps|pe|m|mx|my|mt|mb|ml|mr|gap|gap-x|gap-y|space-x|space-y)';
const OFF_SCALE = [
  ['\\btext-(2xs|base|xl|[2-9]xl)\\b', 'a text size outside the five (xs, label, sm, lg, display)'],
  ['\\btext-\\[[0-9]', 'a one-off text size'],
  [`(^|[\\s:"'\`])-?${SPACE}-\\[[0-9]`, 'a one-off spacing value'],
  [`(^|[\\s:"'\`])-?${SPACE}-(0\\.5|1\\.5|2\\.5|3\\.5|5\\.5|5|7|9|11|12|14)(?![0-9.])`, 'a spacing step off the scale (1 2 3 4 6 8 10 16)'],
  ['\\brounded(-[a-z]+)?-\\[', 'a one-off corner radius'],
];
const DESIGN_SCALE = OFF_SCALE.flatMap(([re, what]) => [
  { selector: `Literal[value=/${re}/]`, message: `${what}: see ui/DESIGN.md` },
  { selector: `TemplateElement[value.raw=/${re}/]`, message: `${what}: see ui/DESIGN.md` },
]);

export default tseslint.config(
  { ignores: ['dist', 'lint', 'node_modules'] },
  js.configs.recommended,
  ...tseslint.configs.recommended,
  {
    files: ['**/*.{ts,tsx}'],
    languageOptions: { globals: { ...globals.browser } },
    plugins: { 'react-hooks': reactHooks },
    rules: {
      'react-hooks/rules-of-hooks': 'error',
      'react-hooks/exhaustive-deps': 'error',
      '@typescript-eslint/no-unused-vars': ['error', { argsIgnorePattern: '^_', varsIgnorePattern: '^_' }],
      'max-lines-per-function': ['error', FUNCTION_LINES],
      complexity: ['error', 12],
      'no-restricted-syntax': ['error', ...DESIGN_SCALE],
    },
  },
  {
    files: ['**/*.test.{ts,tsx}'],
    rules: { 'max-lines-per-function': 'off', 'no-restricted-syntax': 'off' },
  },
);
