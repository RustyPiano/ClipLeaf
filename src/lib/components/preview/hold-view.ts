export class HeldView {
  private node?: HTMLElement;

  keep(node: HTMLElement) {
    if (this.node) return;
    const { scrollTop, scrollLeft } = node;
    this.node = node;
    return (parent: HTMLElement) => {
      if (this.node !== node) return;
      node.inert = true;
      node.ariaHidden = 'true';
      Object.assign(node.style, { position: 'absolute', inset: '0' });
      for (const image of node.querySelectorAll('[data-preview-image]'))
        image.removeAttribute('data-preview-image');
      parent.prepend(node);
      node.scrollTo(scrollLeft, scrollTop);
    };
  }

  async releaseAfter(entering: Element) {
    const { node } = this;
    await Promise.allSettled(entering.getAnimations().map((animation) => animation.finished));
    if (this.node === node) this.release();
  }

  release() {
    this.node?.remove();
    this.node = undefined;
  }
}
