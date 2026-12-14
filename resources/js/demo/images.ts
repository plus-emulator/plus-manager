const pictures = import.meta.glob<string>('./images/*.png', { eager: true, import: 'default', query: '?inline' });

export function demoImage(name: string) {
    return pictures['./images/' + name + '.png'];
}
