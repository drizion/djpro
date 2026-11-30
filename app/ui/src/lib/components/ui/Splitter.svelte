<!-- Divisória arrastável entre painéis (mouse, toque e teclado). Duplo clique restaura o padrão. -->
<script lang="ts">
  let {
    orientation,
    label,
    value,
    min,
    max,
    onchange,
    onreset,
    invert = false,
  }: {
    /** `vertical`: barra em pé, redimensiona a largura. `horizontal`: barra deitada, a altura. */
    orientation: 'vertical' | 'horizontal';
    label: string;
    value: number;
    min: number;
    max: number;
    /** Recebe o novo valor desejado (quem chama aplica os limites). */
    onchange: (v: number) => void;
    onreset?: () => void;
    /** O painel fica depois da divisória (direita/embaixo): arrastar para o lado dele o encolhe. */
    invert?: boolean;
  } = $props();

  let dragging = $state(false);
  let start = { pos: 0, value: 0 };

  const sign = $derived(invert ? -1 : 1);
  const axis = (e: PointerEvent): number => (orientation === 'vertical' ? e.clientX : e.clientY);

  function down(e: PointerEvent): void {
    dragging = true;
    start = { pos: axis(e), value };
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    e.preventDefault();
  }
  function move(e: PointerEvent): void {
    if (dragging) onchange(start.value + sign * (axis(e) - start.pos));
  }
  function up(): void {
    dragging = false;
  }
  function key(e: KeyboardEvent): void {
    const step = e.shiftKey ? 40 : 10;
    const [less, more] = orientation === 'vertical' ? ['ArrowLeft', 'ArrowRight'] : ['ArrowUp', 'ArrowDown'];
    if (e.key === less) onchange(value - sign * step);
    else if (e.key === more) onchange(value + sign * step);
    else if (e.key === 'Home') onchange(min);
    else if (e.key === 'End') onchange(max);
    else return;
    e.preventDefault();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  class="split {orientation}"
  class:on={dragging}
  role="separator"
  aria-orientation={orientation}
  aria-label={label}
  aria-valuenow={Math.round(value)}
  aria-valuemin={min}
  aria-valuemax={max}
  tabindex="0"
  title={label}
  onpointerdown={down}
  onpointermove={move}
  onpointerup={up}
  onpointercancel={up}
  ondblclick={() => onreset?.()}
  onkeydown={key}
></div>

<style>
  .split {
    position: relative;
    flex: none;
    background: var(--border);
    touch-action: none;
    z-index: 2;
  }
  .vertical {
    width: 1px;
    cursor: col-resize;
  }
  .horizontal {
    height: 1px;
    cursor: row-resize;
  }
  /* Área de pegar maior que a linha visível. */
  .split::after {
    content: '';
    position: absolute;
    inset: 0;
  }
  .vertical::after {
    inset: 0 -3px;
  }
  .horizontal::after {
    inset: -3px 0;
  }
  .split:hover,
  .split:focus-visible,
  .split.on {
    background: var(--accent);
    outline: none;
  }
  .vertical:hover,
  .vertical.on,
  .vertical:focus-visible {
    box-shadow: 0 0 0 1px var(--accent);
  }
  .horizontal:hover,
  .horizontal.on,
  .horizontal:focus-visible {
    box-shadow: 0 0 0 1px var(--accent);
  }
</style>
