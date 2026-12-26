import { useEffect, useRef, type ComponentProps, type RefObject } from "react";

function fit(element: HTMLTextAreaElement): void {
  element.style.height = "auto";
  element.style.height = `${element.scrollHeight + element.offsetHeight - element.clientHeight}px`;
}

/** A box for text that is as high as what is in it. */
export function Grows({ value, set, box, ...rest }: { value: string; set: (text: string) => void; box?: RefObject<HTMLTextAreaElement | null> } & Omit<ComponentProps<"textarea">, "value" | "onChange" | "ref">) {
  const own = useRef<HTMLTextAreaElement>(null);
  const ref = box ?? own;
  useEffect(() => {
    // Who goes on with a text goes on at its end.
    if (rest.autoFocus) ref.current!.setSelectionRange(value.length, value.length);
  }, []);
  useEffect(() => fit(ref.current!), [value, ref]);
  useEffect(() => {
    // The same text takes more lines in a narrower box: a phone is turned, a window is made smaller.
    const element = ref.current!;
    let width = element.clientWidth;
    const looks = new ResizeObserver(() => {
      if (element.clientWidth === width) return;
      width = element.clientWidth;
      // Not at once: a browser complains of an observer that changes the size it was told of.
      requestAnimationFrame(() => fit(element));
    });
    looks.observe(element);
    return () => looks.disconnect();
  }, [ref]);
  return <textarea rows={1} {...rest} data-first={rest.autoFocus || undefined} ref={ref} value={value} onChange={({ target }) => set(target.value)} />;
}
