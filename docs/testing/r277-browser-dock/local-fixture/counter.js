const label = document.querySelector('#counter');
document.querySelector('#increment').addEventListener('click', () => {
  label.textContent = String(Number(label.textContent) + 1);
});
