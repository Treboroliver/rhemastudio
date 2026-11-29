<script lang="ts">
  import { onDestroy, onMount } from 'svelte'
  import type { ContextMenuItem } from './contextMenu'

  interface Props {
    x: number
    y: number
    items: ContextMenuItem[]
    t: (key: string, values?: Record<string, string | number>) => string
    onClose: () => void
  }

  let { x, y, items, t, onClose }: Props = $props()

  let menuEl = $state<HTMLDivElement | null>(null)
  let activeIndex = $state(0)
  let openSubmenuId = $state<string | null>(null)
  let subIndex = $state(0)

  const clampedX = $derived(
    typeof window !== 'undefined' ? Math.max(8, Math.min(x, window.innerWidth - 240)) : x
  )
  const clampedY = $derived(
    typeof window !== 'undefined' ? Math.max(8, Math.min(y, window.innerHeight - 260)) : y
  )

  function activate(item: ContextMenuItem) {
    if (item.disabled) return
    if (item.submenu && item.submenu.length > 0) {
      openSubmenuId = item.id
      subIndex = 0
      return
    }
    item.action?.()
    onClose()
  }

  function onKeydown(event: KeyboardEvent) {
    const activeItem = items[activeIndex]
    const activeSub = openSubmenuId ? items.find((i) => i.id === openSubmenuId)?.submenu ?? null : null

    if (event.key === 'Escape') {
      event.preventDefault()
      if (activeSub) {
        openSubmenuId = null
      } else {
        onClose()
      }
      return
    }

    if (activeSub) {
      if (event.key === 'ArrowDown') {
        event.preventDefault()
        subIndex = (subIndex + 1) % activeSub.length
      } else if (event.key === 'ArrowUp') {
        event.preventDefault()
        subIndex = (subIndex - 1 + activeSub.length) % activeSub.length
      } else if (event.key === 'ArrowLeft') {
        event.preventDefault()
        openSubmenuId = null
      } else if (event.key === 'Enter' || event.key === ' ') {
        event.preventDefault()
        const sub = activeSub[subIndex]
        if (sub) activate(sub)
      }
      return
    }

    if (event.key === 'ArrowDown' && items.length > 0) {
      event.preventDefault()
      activeIndex = (activeIndex + 1) % items.length
    } else if (event.key === 'ArrowUp' && items.length > 0) {
      event.preventDefault()
      activeIndex = (activeIndex - 1 + items.length) % items.length
    } else if (event.key === 'ArrowRight' && activeItem?.submenu?.length) {
      event.preventDefault()
      openSubmenuId = activeItem.id
      subIndex = 0
    } else if ((event.key === 'Enter' || event.key === ' ') && activeItem) {
      event.preventDefault()
      activate(activeItem)
    }
  }

  function onWindowPointerDown(event: MouseEvent) {
    if (menuEl && !menuEl.contains(event.target as Node)) {
      onClose()
    }
  }

  onMount(() => {
    menuEl?.focus()
    window.addEventListener('mousedown', onWindowPointerDown)
  })

  onDestroy(() => {
    window.removeEventListener('mousedown', onWindowPointerDown)
  })
</script>

<div
  bind:this={menuEl}
  class="rhema-ctx-menu"
  role="menu"
  tabindex="-1"
  aria-label={t('ctxMenuLabel')}
  style={`left: ${clampedX}px; top: ${clampedY}px;`}
  onkeydown={onKeydown}
  oncontextmenu={(e) => e.preventDefault()}
>
  {#each items as item, idx (item.id)}
    <div
      class="rhema-ctx-row"
      onmouseenter={() => {
        activeIndex = idx
        openSubmenuId = item.submenu?.length ? item.id : null
        subIndex = 0
      }}
    >
      <button
        type="button"
        role="menuitem"
        class="rhema-ctx-item"
        class:active={idx === activeIndex}
        title={item.title}
        aria-haspopup={item.submenu?.length ? 'menu' : undefined}
        aria-expanded={item.submenu?.length ? openSubmenuId === item.id : undefined}
        disabled={item.disabled}
        onclick={() => activate(item)}
      >
        <span>{item.label}</span>
        {#if item.submenu?.length}
          <span aria-hidden="true">▸</span>
        {/if}
      </button>

      {#if item.submenu?.length && openSubmenuId === item.id}
        <div class="rhema-ctx-submenu" role="menu" aria-label={item.label}>
          {#each item.submenu as sub, sIdx (sub.id)}
            <button
              type="button"
              role="menuitem"
              class="rhema-ctx-item"
              class:active={sIdx === subIndex}
              title={sub.title}
              disabled={sub.disabled}
              onclick={() => activate(sub)}
            >
              <span>{sub.label}</span>
            </button>
          {/each}
        </div>
      {/if}
    </div>
  {/each}
</div>
