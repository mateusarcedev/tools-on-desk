import React from 'react';

/**
 * Native, accessible select with the app theme.
 *
 * Why native: the popup list is drawn by the platform (WebKitGTK/WebView2/WKWebView), so it is
 * never clipped by `overflow` containers or modals, keeps full keyboard support (arrows, type-ahead,
 * Enter/Escape) and screen-reader semantics. Theming of that popup comes from `color-scheme`
 * (see tokens.css) and, on Linux, from the window GTK theme synced in `services/theme.ts`.
 *
 * Colors are owned by the `.tod-select` class: inline color/background/border overrides are dropped
 * on purpose, which is what made selects inconsistent (white on WebKitGTK) before.
 */
export interface SelectProps
  extends Omit<React.SelectHTMLAttributes<HTMLSelectElement>, 'size'> {
  /** Shown as a disabled first option when `value` is empty. */
  placeholder?: string;
  /** Disables the control and announces `aria-busy`. */
  loading?: boolean;
  size?: 'sm' | 'md';
  fullWidth?: boolean;
}

const THEME_KEYS = new Set([
  'background',
  'backgroundColor',
  'color',
  'border',
  'borderColor',
  'appearance',
  'WebkitAppearance',
]);

export const Select = React.forwardRef<HTMLSelectElement, SelectProps>(function Select(
  { placeholder, loading = false, size = 'md', fullWidth = false, className, style, disabled, children, value, ...rest },
  ref
) {
  const layoutStyle: React.CSSProperties = {};
  if (style) {
    for (const [key, v] of Object.entries(style)) {
      if (!THEME_KEYS.has(key)) (layoutStyle as Record<string, unknown>)[key] = v;
    }
  }
  if (fullWidth) layoutStyle.width = '100%';
  const isEmpty = value === undefined || value === null || value === '';

  return (
    <select
      ref={ref}
      {...rest}
      value={value ?? ''}
      disabled={disabled || loading}
      aria-busy={loading || undefined}
      data-size={size}
      data-empty={isEmpty || undefined}
      className={['tod-select', className].filter(Boolean).join(' ')}
      style={layoutStyle}
    >
      {placeholder !== undefined && (
        <option value="" disabled={!isEmpty}>
          {loading ? 'Carregando…' : placeholder}
        </option>
      )}
      {children}
    </select>
  );
});
