<div class="p-4 m-2 flex">a</div>
<div class="p-4 m-2 {x} flex underline">b</div>
<div class="  p-4   m-2  ">c</div>
<div class="p-4 m-2{x}flex underline">d</div>
<div class="p-4 p-4 m-2">e</div>
<Comp class="p-4 m-2 flex" />
{#if a}
  <span class="text-sm font-bold p-1">f</span>
{/if}
<svelte:element this="div" class="p-4 m-2">g</svelte:element>

<style>
  .a {
    @apply p-4 m-2 flex;
  }
</style>
