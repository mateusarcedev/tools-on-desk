import { describe, it, expect, vi } from 'vitest';
import React from 'react';
import { readFileSync } from 'node:fs';
import { render, screen, fireEvent } from '@testing-library/react';
import { Select } from '../components/common/Select';

const Controlled: React.FC<{ onChange?: (v: string) => void; initial?: string }> = ({ onChange, initial = '' }) => {
  const [v, setV] = React.useState(initial);
  return (
    <Select
      aria-label="Formato"
      placeholder="Escolha um formato"
      value={v}
      onChange={(e) => {
        setV(e.target.value);
        onChange?.(e.target.value);
      }}
    >
      <option value="9:16">Vertical 9:16</option>
      <option value="16:9">Horizontal 16:9</option>
      <option value="1:1" disabled>
        Quadrado (indisponível)
      </option>
    </Select>
  );
};

describe('Select', () => {
  it('renders a native, labelled combobox with the theme class', () => {
    render(<Controlled />);
    const el = screen.getByRole('combobox', { name: 'Formato' });
    expect(el.tagName).toBe('SELECT');
    expect(el).toHaveClass('tod-select');
  });

  it('shows the placeholder for an empty value and marks it as empty', () => {
    render(<Controlled />);
    const el = screen.getByRole('combobox', { name: 'Formato' }) as HTMLSelectElement;
    expect(el.value).toBe('');
    expect(el.selectedOptions[0].textContent).toBe('Escolha um formato');
    expect(el).toHaveAttribute('data-empty');
  });

  it('selects a value and the placeholder becomes unselectable', () => {
    const onChange = vi.fn();
    render(<Controlled onChange={onChange} />);
    const el = screen.getByRole('combobox', { name: 'Formato' }) as HTMLSelectElement;
    fireEvent.change(el, { target: { value: '16:9' } });
    expect(onChange).toHaveBeenCalledWith('16:9');
    expect(el.value).toBe('16:9');
    expect(el).not.toHaveAttribute('data-empty');
    expect((screen.getByRole('option', { name: 'Escolha um formato' }) as HTMLOptionElement).disabled).toBe(true);
  });

  it('is focusable (native keyboard handling) and keeps disabled options unselectable', () => {
    const onChange = vi.fn();
    render(<Controlled onChange={onChange} />);
    const el = screen.getByRole('combobox', { name: 'Formato' }) as HTMLSelectElement;
    expect(el.tabIndex).toBe(0);
    el.focus();
    expect(el).toHaveFocus();
    fireEvent.change(el, { target: { value: '9:16' } });
    expect(el.value).toBe('9:16');
    expect((screen.getByRole('option', { name: /Quadrado/ }) as HTMLOptionElement).disabled).toBe(true);
  });

  it('disabled and loading states block interaction and announce busy', () => {
    const { rerender } = render(
      <Select aria-label="Modelo" value="" onChange={() => {}} disabled>
        <option value="a">A</option>
      </Select>
    );
    expect(screen.getByRole('combobox', { name: 'Modelo' })).toBeDisabled();
    rerender(
      <Select aria-label="Modelo" value="" onChange={() => {}} loading placeholder="Modelo">
        <option value="a">A</option>
      </Select>
    );
    const el = screen.getByRole('combobox', { name: 'Modelo' });
    expect(el).toBeDisabled();
    expect(el).toHaveAttribute('aria-busy', 'true');
    expect(screen.getByRole('option', { name: 'Carregando…' })).toBeInTheDocument();
  });

  it('drops inline color/background/border overrides but keeps layout styles', () => {
    render(
      <Select aria-label="X" value="a" onChange={() => {}} style={{ background: '#fff', color: '#000', border: '1px solid red', flex: 1, minWidth: 120 }}>
        <option value="a">A</option>
      </Select>
    );
    const el = screen.getByRole('combobox', { name: 'X' });
    expect(el.style.background).toBe('');
    expect(el.style.color).toBe('');
    expect(el.style.border).toBe('');
    expect(el.style.flex).toContain('1');
    expect(el.style.minWidth).toBe('120px');
  });

  it('size and fullWidth are applied', () => {
    render(
      <Select aria-label="S" value="a" onChange={() => {}} size="sm" fullWidth>
        <option value="a">A</option>
      </Select>
    );
    const el = screen.getByRole('combobox', { name: 'S' });
    expect(el).toHaveAttribute('data-size', 'sm');
    expect(el.style.width).toBe('100%');
  });
});

describe('theme contract for native controls', () => {
  const css = readFileSync('src/styles/tokens.css', 'utf8');
  it('declares color-scheme for dark and light so native popups follow the theme', () => {
    expect(css).toMatch(/:root\s*{[^}]*color-scheme:\s*dark/s);
    expect(css).toMatch(/\[data-theme="light"\]\s*{[^}]*color-scheme:\s*light/s);
  });
  it('the select class removes native appearance and has a visible focus style', () => {
    expect(css).toMatch(/\.tod-select\s*{[^}]*appearance:\s*none/s);
    expect(css).toMatch(/\.tod-select:focus-visible/);
  });
  it('no raw <select> remains outside the shared component', async () => {
    const { execSync } = await import('node:child_process');
    const hits = execSync("grep -rln '<select' src --include=*.tsx || true", { encoding: 'utf8' })
      .split('\n')
      .filter((f) => f && !f.includes('/tests/') && !f.endsWith('common/Select.tsx'));
    expect(hits).toEqual([]);
  });
});
