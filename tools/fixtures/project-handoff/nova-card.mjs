// Consumes the reviewed design props without replacing the existing Card,
// Button, project styles, or token declarations. The bag is a local fixture.
const card = document.querySelector('[data-op-card]');
const button = card.querySelector('button[data-op-slot]');
const bag = document.querySelector('.bag small');
const receipt = document.querySelector('#nova-handoff-receipt');

try {
  const response = await fetch(new URL('./nova-card.json', import.meta.url));
  if (!response.ok) throw new Error('No mapped design data');
  const { props } = await response.json();
  for (const slot of ['title', 'description', 'price', 'actionText', 'actionLabel']) {
    if (typeof props?.[slot] !== 'string') throw new Error(`Missing design prop ${slot}`);
  }
  for (const element of card.querySelectorAll('[data-op-slot]')) {
    element.textContent = props[element.dataset.opSlot];
  }
  button.setAttribute('aria-label', props.actionLabel);
  button.addEventListener('click', () => {
    const count = Number(bag.textContent) + 1;
    bag.textContent = String(count);
    receipt.textContent = `Added ${props.title} to bag. ${count} items.`;
  });
} catch {
  receipt.textContent = 'Product design data is unavailable. Build the local handoff first.';
}
